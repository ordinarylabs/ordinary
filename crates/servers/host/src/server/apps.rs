use crate::server::{
    OrdinaryHostServerState, Server, Servers, WrappedOrdinaryAppServer, WrappedOrdinaryProxyServer,
    ops,
};
use getrandom::{SysRng, rand_core::UnwrapErr};
use ordinary_app::server::OrdinaryAppServer;
use ordinary_auth::validate_domain;
use ordinary_config::{OrdinaryAppConfig, check_config_against_limits};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::watch::{Receiver, Sender};
use tracing::Instrument;
use x25519_dalek::{PublicKey, StaticSecret};

#[expect(clippy::too_many_lines)]
pub(crate) async fn start(apps_dir: &Path, state: &Arc<OrdinaryHostServerState>) {
    let state_clone = state.clone();

    let host_config = state.config.read().await;
    let host_limits = host_config.limits.clone();
    drop(host_config);

    // todo: sleep this for 2 seconds or something to wait for the server to get started up

    let entries = match fs::read_dir(apps_dir) {
        Ok(entries) => entries.flatten().collect::<Vec<_>>(),
        Err(err) => {
            tracing::error!(%err, file = %file!(), line = %line!());
            vec![]
        }
    };

    for entry in entries {
        let path = entry.path();

        if let Some(file_name) = entry.file_name().to_str()
            && !validate_domain(&state.app_domains, file_name)
        {
            continue;
        }

        if let Ok(mut dir) = path.read_dir()
            && dir.next().is_none()
        {
            tracing::warn!(domain = %entry.file_name().display(), "not setup");
            continue;
        }

        let config_path = path.join(ordinary_config::HOST_CONFIG_FILENAME);
        let killed_path = path.join("killed");

        let config = match OrdinaryAppConfig::read_server(&path, Some(state.domain.as_ref())) {
            Ok(config) => config,
            Err(err) => {
                if !entry.path().join("erased").exists() {
                    if let Some(path_str) = config_path.to_str() {
                        tracing::warn!(%err, path = path_str, "failed to read config file");
                    } else {
                        tracing::warn!(%err, "failed to read config file");
                    }
                }
                continue;
            }
        };

        let domain = match config.domain(Some(state.domain.as_ref())) {
            Ok(domain) => domain,
            Err(err) => {
                tracing::error!(%err, file = %file!(), line = %line!(), "failed to get domain");
                continue;
            }
        };

        if !validate_domain(&state.app_domains, &domain) {
            tracing::error!(file = %file!(), line = %line!(), %domain, "invalid");
            continue;
        }

        let app_span = state
            .server_span
            .clone()
            .in_scope(|| tracing::info_span!("app", domain = %domain));

        if let Err(err) = check_config_against_limits(
            &config,
            Some(state.domain.as_ref()),
            &host_limits,
            &state.privileged_domains,
        ) {
            app_span.in_scope(|| {
                tracing::error!(%err, file = %file!(), line = %line!(), "failed limits check");
            });

            continue;
        }

        if state.stored_logs
            && let Some(monitor) = &*state.monitor
            && let Err(err) = monitor.add(
                domain.as_str(),
                &config
                    .cnames(Some(state.domain.as_ref()))
                    .unwrap_or_default(),
            )
        {
            app_span.in_scope(|| {
                tracing::error!(%err, file = %file!(), line = %line!(), "failed to add domain to log manager");
            });
        }

        let (auth, storage) =
            match ops::app::dbs(&state_clone, &config, &path, Some(app_span.clone())).await {
                Ok(res) => res,
                Err(err) => {
                    app_span.in_scope(|| {
                    tracing::error!(%err, file = %file!(), line = %line!(), "failed to init dbs");
                });

                    continue;
                }
            };

        let (_ports, app, terminate_tx, terminate_rx) = match ops::app::start(
            &state_clone,
            &config,
            &path,
            auth,
            storage,
            entry.path().join("certs"),
            Some(app_span.clone()),
        )
        .await
        {
            Ok(res) => res,
            Err(err) => {
                app_span.in_scope(|| {
                    tracing::error!(%err, file = %file!(), line = %line!(), "failed to start app");
                });

                continue;
            }
        };

        copy_app_servers_to_host_servers(&state_clone.servers, &app, &terminate_tx, &terminate_rx)
            .await;

        if killed_path.exists() {
            async {
                if let Ok(since) = tokio::fs::read_to_string(killed_path).await {
                    tracing::info!(%since, "killed");
                }
            }
            .instrument(app_span)
            .await;
        }
    }
}

pub async fn copy_app_servers_to_host_servers(
    servers: &Servers,
    app: &Arc<OrdinaryAppServer>,
    terminate_tx: &Sender<bool>,
    terminate_rx: &Receiver<bool>,
) {
    let app_clone = app.clone();

    for (port, routers) in app_clone.servers.list() {
        for (domain, server) in routers {
            let server = match server {
                ordinary_app::server::Server::App {
                    service: _,
                    acme_tls,
                    server_tls,
                } => {
                    let mut rng = UnwrapErr(SysRng);
                    let static_secret = StaticSecret::random_from_rng(&mut rng);
                    let public_key = PublicKey::from(&static_secret);

                    Server::App(Arc::new(WrappedOrdinaryAppServer {
                        inner: app.clone(),
                        terminate_tx: terminate_tx.clone(),
                        terminate_rx: terminate_rx.clone(),
                        dh_keypair: (static_secret, public_key),
                        acme_tls: acme_tls.clone(),
                        server_tls: server_tls.clone(),
                    }))
                }
                ordinary_app::server::Server::HttpProxy {
                    service,
                    acme_tls,
                    server_tls,
                } => Server::HttpProxy(Arc::new(WrappedOrdinaryProxyServer {
                    service: (**service).clone(),
                    terminate_rx: terminate_rx.clone(),
                    acme_tls: acme_tls.clone(),
                    server_tls: server_tls.clone(),
                })),
                ordinary_app::server::Server::TcpProxy {
                    addr,
                    acme_tls,
                    server_tls,
                } => Server::TcpProxy {
                    addr: *addr,
                    terminate_rx: terminate_rx.clone(),
                    acme_tls: acme_tls.clone(),
                    server_tls: server_tls.clone(),
                },
            };

            servers
                .insert(*port, std::slice::from_ref(domain), &server)
                .await;
        }
    }
}
