use crate::server::{
    OrdinaryHostServerState, ProvisionMode, Server, WrappedOrdinaryAppServer,
    WrappedOrdinaryProxyServer, ops,
};
use getrandom::{SysRng, rand_core::UnwrapErr};
use hashbrown::HashMap;
use ordinary_auth::validate_domain;
use ordinary_config::{OrdinaryAppConfig, check_config_against_limits};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use tracing::Instrument;
use x25519_dalek::{PublicKey, StaticSecret};

#[expect(clippy::too_many_lines)]
pub(crate) async fn start(apps_dir: &Path, state: &Arc<OrdinaryHostServerState>) {
    let state_clone = state.clone();

    let shared_rt = tokio::runtime::Handle::current();

    let host_config = state.config.read().await;
    let host_limits = host_config.limits.clone();
    drop(host_config);

    // todo: sleep this for 2 seconds or something to wait for the server to get started up

    let mut servers = state_clone.servers.0.write().await;

    let entries = match fs::read_dir(apps_dir) {
        Ok(entries) => entries.flatten().collect::<Vec<_>>(),
        Err(err) => {
            tracing::error!(%err);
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

        let config = match OrdinaryAppConfig::get(&path, Some(state.domain.as_ref()), false) {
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
                tracing::error!(%err, "failed to get domain");
                continue;
            }
        };

        if !validate_domain(&state.app_domains, &domain) {
            tracing::error!(%domain, "invalid");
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
                tracing::error!(%err, "failed limits check");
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
                tracing::error!(%err, "failed to add domain to log manager");
            });
        }

        let (auth, storage) =
            match ops::app::dbs(&state_clone, &config, &path, Some(app_span.clone())).await {
                Ok(res) => res,
                Err(err) => {
                    app_span.in_scope(|| {
                        tracing::error!(%err, "failed to init dbs");
                    });

                    continue;
                }
            };

        let (ports_res, app, terminate_tx, terminate_rx, stream_tx, acme_config, server_config) =
            match ops::app::start(
                &state_clone,
                &config,
                &path,
                auth,
                storage,
                state_clone
                    .provision_mode
                    .as_ref()
                    .unwrap_or(&ProvisionMode::SelfSigned)
                    .clone(),
                entry.path().join("certs"),
                shared_rt.clone(),
                Some(app_span.clone()),
            )
            .await
            {
                Ok(res) => res,
                Err(err) => {
                    app_span.in_scope(|| {
                        tracing::error!(%err, "failed to start app");
                    });

                    continue;
                }
            };

        for (port, routers) in &app.servers.0 {
            for (domain, router) in routers {
                let ordinary_app::server::Server::HttpProxy(router) = router else {
                    continue;
                };

                if let Some(map) = servers.get_mut(port) {
                    map.insert(
                        domain.clone(),
                        Server::HttpProxy(Arc::new(WrappedOrdinaryProxyServer {
                            service: (**router).clone(),
                            terminate_rx: terminate_rx.clone(),
                            acme_config: acme_config.clone(),
                            server_config: server_config.clone(),
                        })),
                    );
                } else {
                    let mut map = HashMap::new();

                    map.insert(
                        domain.clone(),
                        Server::HttpProxy(Arc::new(WrappedOrdinaryProxyServer {
                            service: (**router).clone(),
                            terminate_rx: terminate_rx.clone(),
                            acme_config: acme_config.clone(),
                            server_config: server_config.clone(),
                        })),
                    );

                    servers.insert(*port, map);
                }
            }
        }

        let cnames = app.config.cnames(Some(state.domain.as_ref()));

        let mut rng = UnwrapErr(SysRng);
        let static_secret = StaticSecret::random_from_rng(&mut rng);
        let public_key = PublicKey::from(&static_secret);

        let app = Arc::new(WrappedOrdinaryAppServer {
            port: ports_res.app.unwrap_or_default(),
            app,
            terminate_tx,
            terminate_rx,
            stream_tx,
            dh_keypair: (static_secret, public_key),
        });

        if let Some(map) = servers.get_mut(&0) {
            if let Some(cnames) = cnames {
                for cname in cnames {
                    map.insert(cname, Server::App(app.clone()));
                }
            }

            map.insert(domain, Server::App(app));
        }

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
