// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::{OrdinaryAppServer, Server, ops};
use anyhow::bail;
use axum::Router;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::Redirect;
use axum::routing::get;
use hashbrown::{HashMap, HashSet};
use ordinary_server_utils::metrics::setup_metrics;
use ordinary_server_utils::middleware::{ServiceKind, apply_common_middleware};
use ordinary_server_utils::tcp::{
    ConnectionKind, ListenerProto, get_conn_span, get_handshake_and_deadline, get_listener_span,
    handle_tls_handshake,
};
use ordinary_server_utils::{
    NODE_ID, ORDINARYD_SEMVER, ProvisionMode, SecurityMode, WrappedRedactedHashingAlg,
    build_lets_encrypt_tls, get_host_fwd, redirect_service, rustls_server_config_from_bytes,
    rustls_server_config_from_paths, start_insecure, start_insecure_service, start_local_certs,
};
use rustc_hash::FxHashMap;
use rustls_acme::rustls::ServerConfig;
use std::net::Ipv6Addr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tracing::Instrument;

pub type ProxyListeners = FxHashMap<u16, HashMap<String, TcpListener>>;

#[expect(clippy::too_many_lines, clippy::too_many_arguments)]
pub async fn start<P, F>(
    server: &OrdinaryAppServer,
    host: Option<&str>,
    listener: TcpListener,
    redirect_listener: Option<TcpListener>,
    proxy_listeners: Option<ProxyListeners>,
    mode: SecurityMode<P>,
    acme_config: Option<Arc<ServerConfig>>,
    server_config: Option<Arc<ServerConfig>>,
    signal: fn() -> F,
    skip_metrics: bool,
) -> anyhow::Result<()>
where
    P: AsRef<Path> + std::fmt::Debug,
    F: Future<Output = ()> + Send + 'static,
{
    let span = tracing::info_span!("ordinaryd", version = %*ORDINARYD_SEMVER, node = %*NODE_ID, pid = std::process::id());
    let span_clone = span.clone();

    let log_ips = server.log_ips;

    let redacted_hash = if let Some(logging) = &server.config.logging
        && let Some(server) = &logging.server
        && let Some(credentials) = &server.credentials
    {
        Arc::new(Some(WrappedRedactedHashingAlg(credentials.clone())))
    } else {
        Arc::new(None)
    };

    let mut cnames = HashSet::new();

    if let Some(c) = &server.config.cnames(host) {
        for cname in c {
            cnames.insert(cname.clone());
        }
    }

    let cnames = Arc::new(cnames);
    let cnames_clone = cnames.clone();

    let domain_string = Arc::new(server.config.domain(host)?);
    let domain = domain_string.clone();

    let (signal_tx, signal_rx) = watch::channel(());
    let (close_tx, close_rx) = watch::channel(());

    let signal_span = span.clone();

    tokio::spawn(async move {
        signal().await;

        signal_span.in_scope(|| {
            tracing::warn!("graceful shutdown");
        });

        drop(signal_rx);
    });

    if !skip_metrics
        && let Some(metrics) = &server.config.metrics
        && let Some(metrics_port) = &metrics.port
    {
        {
            let mut lock = server.state.metrics.write();
            *lock = Some(setup_metrics(signal_tx.clone())?);
        }

        let service = Router::new().route("/metrics", get(ops::metrics::metrics));

        let service = apply_common_middleware(
            service,
            &server.state,
            Some(&span_clone),
            Some(server.state.domain.clone()),
            server.state.log_headers,
            server.state.log_ips,
            redacted_hash.clone(),
            ServiceKind::Metrics,
            Some(
                host.map(ToString::to_string)
                    .unwrap_or(server.state.domain.clone()),
            ),
        );

        let metrics_listener = TcpListener::bind((Ipv6Addr::UNSPECIFIED, *metrics_port)).await?;
        let local_addr = metrics_listener.local_addr()?;

        let listener_span = get_listener_span(&span, &local_addr, &ListenerProto::Tcp);

        listener_span.in_scope(|| {
            tracing::info!(provision = %"insecure", "listening");
        });

        let signal_tx = signal_tx.clone();
        let close_rx = close_rx.clone();

        tokio::spawn(async move {
            if let Err(err) = start_insecure_service(
                &metrics_listener,
                log_ips,
                &signal_tx,
                &close_rx,
                &listener_span,
                service,
            )
            .await
            {
                tracing::error!(%err, "server closed");
            }
        });
    }

    if let Some(listener) = redirect_listener {
        let log_headers = server.log_headers;
        let local_addr = listener.local_addr()?;

        let domain = domain.clone();

        let listener_span = get_listener_span(&span, &local_addr, &ListenerProto::Tcp);

        listener_span.in_scope(|| {
            tracing::info!(provision = %"insecure", "listening");
        });

        let signal_tx = signal_tx.clone();
        let close_rx = close_rx.clone();

        let handler =
            async move |uri: Uri, headers: HeaderMap| -> anyhow::Result<Redirect, StatusCode> {
                // todo: handle localhost redirecting
                if let Some(host) = get_host_fwd(&headers, &uri, None)
                    && (host == *domain || cnames_clone.contains(host))
                    && let Some(path_and_query) = uri.path_and_query()
                {
                    return Ok(Redirect::permanent(&format!(
                        "https://{host}{}",
                        path_and_query.as_str()
                    )));
                }

                Err(StatusCode::NOT_FOUND)
            };

        let service = redirect_service(
            &span_clone,
            redacted_hash,
            log_headers,
            log_ips,
            handler,
            (),
            None,
        );

        tokio::spawn(async move {
            if let Err(err) = start_insecure_service(
                &listener,
                log_ips,
                &signal_tx,
                &close_rx,
                &listener_span,
                service,
            )
            .await
            {
                tracing::error!(%err, "server closed");
            }
        });
    }

    let local_addr = listener.local_addr()?;

    match mode {
        SecurityMode::Insecure => {
            if let Some(proxy_listeners) = proxy_listeners {
                for (_port, listeners) in proxy_listeners {
                    for (_domain, listener) in listeners {
                        let local_addr = listener.local_addr()?;

                        let listener_span =
                            get_listener_span(&span, &local_addr, &ListenerProto::Tcp);

                        listener_span.in_scope(|| {
                            tracing::info!(provision = %"insecure", "listening");
                        });

                        let servers = server.servers.clone();

                        let signal_tx = signal_tx.clone();
                        let close_rx = close_rx.clone();

                        tokio::spawn(async move {
                            if let Err(err) = start_insecure(
                                &listener,
                                log_ips,
                                &signal_tx,
                                &close_rx,
                                &listener_span,
                                &servers.clone(),
                            )
                            .await
                            {
                                tracing::error!(%err, "server closed");
                            }
                        });
                    }
                }
            }

            let listener_span = get_listener_span(&span, &local_addr, &ListenerProto::Tcp);

            listener_span.in_scope(|| {
                tracing::info!(provision = %"insecure", "listening");
            });

            start_insecure(
                &listener,
                log_ips,
                &signal_tx,
                &close_rx,
                &listener_span,
                &server.servers.clone(),
            )
            .await?;
        }
        SecurityMode::Secure(cert_dir_path, provision) => {
            match provision {
                ProvisionMode::SelfSigned | ProvisionMode::Custom => {
                    let app_secrets = server.config.app_tls_from_secrets(host);
                    let app_paths = server.config.app_tls_from_fs(host);

                    let rustls_config = get_local_certs(
                        server,
                        &cert_dir_path,
                        &provision,
                        app_secrets,
                        app_paths,
                    )?;

                    if let Some(proxy_listeners) = proxy_listeners {
                        let signal_tx = signal_tx.clone();
                        let close_rx = close_rx.clone();
                        let span_clone = span.clone();

                        for (_port, listeners) in proxy_listeners {
                            for (domain, listener) in listeners {
                                let proxy_secrets = server.config.proxy_tls_from_secrets(&domain);
                                let proxy_paths = server.config.proxy_tls_from_fs(&domain);

                                let rustls_config = get_local_certs(
                                    server,
                                    &cert_dir_path,
                                    &provision,
                                    proxy_secrets,
                                    proxy_paths,
                                )
                                .unwrap_or(rustls_config.clone());

                                let local_addr = listener.local_addr()?;
                                let span_clone = span_clone.clone();

                                let listener_span = get_listener_span(
                                    &span_clone,
                                    &local_addr,
                                    &ListenerProto::Tcp,
                                );

                                listener_span.in_scope(|| {
                                    tracing::info!(%domain, %provision, "listening");
                                });

                                let rustls_config = rustls_config.clone();

                                let signal_tx = signal_tx.clone();
                                let close_rx = close_rx.clone();

                                let servers_clone = server.servers.clone();

                                tokio::spawn(async move {
                                    if let Err(err) = start_local_certs(
                                        &listener,
                                        log_ips,
                                        &signal_tx,
                                        &close_rx,
                                        rustls_config,
                                        &listener_span,
                                        &servers_clone,
                                    )
                                    .await
                                    {
                                        tracing::error!(%err);
                                    }
                                });
                            }
                        }
                    }

                    let listener_span = get_listener_span(&span, &local_addr, &ListenerProto::Tcp);

                    listener_span.in_scope(|| {
                        tracing::info!(%domain, %provision, "listening");
                    });

                    start_local_certs(
                        &listener,
                        log_ips,
                        &signal_tx,
                        &close_rx,
                        rustls_config,
                        &listener_span,
                        &server.servers.clone(),
                    )
                    .await?;
                }
                ProvisionMode::LetsEncryptStaging | ProvisionMode::LetsEncryptProduction => {
                    let (state, challenge_rustls_config, default_rustls_config) =
                        if let Some(acme_config) = acme_config
                            && let Some(server_config) = server_config
                        {
                            (None, acme_config, server_config)
                        } else {
                            let mut domains = vec![domain.to_string()];

                            if let Some(cnames) = &server.config.cnames(host) {
                                for cname in cnames {
                                    domains.push(cname.to_owned());
                                }

                                if let Some(http_config) = &server.config.http
                                    && let Some(proxies) = &http_config.proxies
                                {
                                    for proxy in proxies {
                                        if let Some(custom_domain) = &proxy.domain {
                                            domains.push(custom_domain.to_owned());
                                        }
                                    }
                                }
                            }

                            let contacts = server
                                .config
                                .contacts
                                .as_ref()
                                .unwrap_or(&vec![])
                                .iter()
                                .map(|c| format!("mailto:{c}"))
                                .collect::<Vec<String>>();

                            let (acme_state, challenge_rustls_config, default_rustls_config) =
                                build_lets_encrypt_tls(
                                    cert_dir_path,
                                    &provision,
                                    &domains,
                                    contacts,
                                )?;

                            (
                                Some(acme_state),
                                challenge_rustls_config,
                                default_rustls_config,
                            )
                        };

                    let acme_span = span.in_scope(|| {
                        let cnames_list = server.config.cnames(host).unwrap_or_default();

                        #[cfg(tracing_unstable)]
                        let cnames = tracing::field::valuable(&cnames_list);
                        #[cfg(not(tracing_unstable))]
                        let cnames = tracing::field::debug(&cnames_list);

                        tracing::info_span!(
                            "acme",
                            %domain,
                            cnames,
                            %provision
                        )
                    });

                    if let Some(state) = state {
                        ordinary_server_utils::acme_task(
                            acme_span.clone(),
                            state,
                            signal_tx.clone(),
                            None,
                        );
                    }

                    let port = local_addr.port();

                    let listener_span = get_listener_span(&span, &local_addr, &ListenerProto::Tcp);

                    listener_span.in_scope(|| {
                        tracing::info!(%domain, %provision, "listening");
                    });

                    loop {
                        let fut = tokio::select! {
                            conn = listener.accept() => conn,
                            () = signal_tx.closed() => {
                                listener_span.in_scope(|| {
                                   tracing::warn!("not accepting new connections");
                                });
                                break;
                            }
                        };

                        let (cnx, addr) = match fut {
                            Ok(res) => res,
                            Err(err) => {
                                let conn_span = get_conn_span(log_ips, &listener_span, None, None);

                                conn_span.in_scope(|| {
                                    tracing::warn!(%err, "failed");
                                });

                                continue;
                            }
                        };

                        let servers = server.servers.clone();

                        let challenge_rustls_config = challenge_rustls_config.clone();
                        let default_rustls_config = default_rustls_config.clone();
                        let signal_tx = signal_tx.clone();
                        let close_rx = close_rx.clone();

                        let listener_span = listener_span.clone();

                        tokio::spawn(async move {
                            let Ok((deadline, start_handshake)) =
                                get_handshake_and_deadline(log_ips, cnx, &addr, &listener_span)
                                    .await
                            else {
                                return;
                            };

                            let client_hello = start_handshake.client_hello();

                            let conn_span = get_conn_span(
                                log_ips,
                                &listener_span,
                                Some(&addr),
                                Some(&client_hello),
                            );

                            if let Some(sni) = client_hello.server_name() {
                                if let Some(server) = servers.0.get(&0).and_then(|map| map.get(sni))
                                {
                                    let conn_span_clone = conn_span.clone();

                                    async {
                                        let component = match server {
                                            Server::App(router) | Server::HttpProxy(router) => {
                                                ConnectionKind::Http((**router).clone())
                                            }
                                            Server::TcpProxy(proxied_addr) => {
                                                ConnectionKind::Tcp(*proxied_addr)
                                            }
                                        };

                                        handle_tls_handshake(
                                            port,
                                            conn_span_clone,
                                            start_handshake,
                                            component,
                                            addr,
                                            Some(challenge_rustls_config),
                                            default_rustls_config,
                                            &signal_tx,
                                            &close_rx,
                                            None,
                                            deadline,
                                        )
                                        .await;
                                    }
                                    .instrument(conn_span)
                                    .await;
                                } else {
                                    conn_span.in_scope(|| tracing::warn!("no match"));
                                }
                            } else {
                                // todo: handle the no SNI with a response from the primary app
                                conn_span.in_scope(|| tracing::warn!("no sni"));
                            }
                        });
                    }
                }
            }

            drop(listener);
        }
    }

    drop(close_rx);

    span.in_scope(|| {
        tracing::warn!(
            "waiting for {} task(s) to finish",
            close_tx.receiver_count()
        );
    });

    close_tx.closed().await;

    Ok(())
}

fn get_local_certs<P>(
    server: &OrdinaryAppServer,
    cert_dir_path: &P,
    provision: &ProvisionMode,
    secret_names: Option<(String, String)>,
    cert_paths: Option<(PathBuf, PathBuf)>,
) -> anyhow::Result<Arc<ServerConfig>>
where
    P: AsRef<Path>,
{
    Ok(if *provision == ProvisionMode::SelfSigned {
        let cert_dir_path = cert_dir_path.as_ref();

        ordinary_server_utils::generate_self_signed_loopback_certs(cert_dir_path)?;

        rustls_server_config_from_paths(
            cert_dir_path.join("key.pem"),
            cert_dir_path.join("crt.pem"),
        )?
    } else if let Some((key_name, cert_name)) = secret_names {
        let Some(key_secret) = server.state.storage.secrets.get(&key_name)? else {
            bail!("key_secret not found");
        };
        let Some(cert_secret) = server.state.storage.secrets.get(&cert_name)? else {
            bail!("cert_secret not found");
        };

        rustls_server_config_from_bytes(key_secret.as_ref(), cert_secret.as_ref())?
    } else if let Some((key_path, cert_path)) = cert_paths {
        rustls_server_config_from_paths(key_path, cert_path)?
    } else {
        bail!("no valid cert configuration");
    })
}
