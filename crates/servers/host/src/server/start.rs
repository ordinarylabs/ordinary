// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use super::router;
use crate::server::{OrdinaryHostServer, OrdinaryHostServerState, ProvisionMode, Server, ops};
use anyhow::bail;
use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::Redirect;
use axum::routing::get;
use hashbrown::HashMap;
use ordinary_config::RedactedHashAlg;
use ordinary_server_utils::middleware::{ServiceKind, apply_common_middleware};
use ordinary_server_utils::tcp::{
    ConnectionKind, ListenerProto, get_conn_span, get_handshake_and_deadline, get_listener_span,
    handle_tls_handshake,
};
use ordinary_server_utils::{
    SecurityMode, WrappedRedactedHashingAlg, build_lets_encrypt_tls, get_host_fwd,
    redirect_service, rustls_server_config_from_paths, start_insecure, start_insecure_service,
    start_local_certs,
};
use std::net::Ipv6Addr;
use std::path::Path;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tracing::{Instrument, Span};

#[expect(
    clippy::too_many_arguments,
    clippy::fn_params_excessive_bools,
    clippy::too_many_lines
)]
#[inline]
pub async fn start<P, F>(
    server: &OrdinaryHostServer,
    server_span: Span,
    mode: SecurityMode<P>,
    listener: TcpListener,
    secure_cookies: bool,
    log_headers: bool,
    log_ips: bool,
    log_sizes: bool,
    redirect_listener: Option<TcpListener>,
    dedicated_ports: bool,
    stored_logs: bool,
    redacted_hash: Option<RedactedHashAlg>,
    openapi: bool,
    swagger: bool,
    signal: fn() -> F,
    danger_dns_no_verify: bool,
) -> anyhow::Result<()>
where
    P: AsRef<Path> + std::clone::Clone,
    F: Future<Output = ()> + Send + 'static,
{
    let server_span_clone = server_span.clone();
    let server_span_clone2 = server_span.clone();

    let host_domain_clone = server.config.domain.clone();
    let host_domain_clone2 = server.config.domain.clone();

    let (signal_tx, signal_rx) = watch::channel(());
    let (close_tx, close_rx) = watch::channel(());

    let redacted_hash = if let Some(redacted_hash) = redacted_hash {
        Arc::new(Some(WrappedRedactedHashingAlg(redacted_hash)))
    } else {
        Arc::new(None)
    };

    let (state, service) = router::host_service(
        server,
        &signal_tx,
        server_span,
        &mode,
        secure_cookies,
        log_headers,
        log_ips,
        log_sizes,
        dedicated_ports,
        stored_logs,
        redacted_hash.clone(),
        openapi,
        swagger,
        danger_dns_no_verify,
    )
    .await?;

    {
        let mut writer = state.servers.0.write().await;
        let port = &listener.local_addr()?.port();

        if let Some(map) = writer.get_mut(port) {
            map.insert("A".to_string(), Server::Host(Arc::new(service.clone())));
        } else {
            let mut map = HashMap::new();
            map.insert("A".to_string(), Server::Host(Arc::new(service.clone())));

            writer.insert(*port, map);
        }
    }

    let local_addr = listener.local_addr()?;

    let span = server_span_clone2;

    {
        let mut signal_tx_lock = state.signal_tx.write();
        *signal_tx_lock = Some(signal_tx.clone());

        let mut close_rx_lock = state.close_rx.write();
        *close_rx_lock = Some(close_rx.clone());
    }

    let span_clone = span.clone();

    let signal_tx_clone = state.signal_tx.clone();

    tokio::spawn(async move {
        signal().await;

        span_clone.in_scope(|| {
            tracing::warn!("graceful shutdown");
        });

        {
            let mut signal_tx_lock = signal_tx_clone.write();
            *signal_tx_lock = None;
        }

        drop(signal_rx);
    });

    if let Some(metrics) = &server.config.metrics
        && let Some(metrics_port) = &metrics.port
    {
        let service = Router::new().route("/metrics", get(ops::metrics::metrics));

        let service = apply_common_middleware(
            service,
            &state,
            Some(&server_span_clone),
            Some(host_domain_clone),
            log_headers,
            log_ips,
            redacted_hash.clone(),
            ServiceKind::Metrics,
            Some(host_domain_clone2),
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
        // todo: handle connections on the redirect listener
        // todo: such that a gauge!() can track TCP connections

        let host_domain = server.config.domain.clone();
        let host_domain_clone = host_domain.clone();

        let local_addr = listener.local_addr()?;
        let state_clone = state.clone();

        let redacted_hash_clone = redacted_hash.clone();

        let listener_span = get_listener_span(&span, &local_addr, &ListenerProto::Tcp);

        listener_span.in_scope(|| {
            tracing::info!(provision = %"insecure", "listening");
        });

        let handler = async move |uri: Uri,
                                  headers: HeaderMap,
                                  State(state): State<Arc<OrdinaryHostServerState>>|
                    -> Result<Redirect, StatusCode> {
            // todo: handle localhost redirecting

            if let Some(host) = get_host_fwd(&headers, &uri, None) {
                if host == host_domain
                    && let Some(path_and_query) = uri.path_and_query()
                {
                    return Ok(Redirect::permanent(&format!(
                        "https://{host_domain}{}",
                        path_and_query.as_str()
                    )));
                }

                let apps = state.servers.0.read().await;

                if apps.get(&0).is_some_and(|map| map.contains_key(host))
                    && let Some(path_and_query) = uri.path_and_query()
                {
                    return Ok(Redirect::permanent(&format!(
                        "https://{host}{}",
                        path_and_query.as_str()
                    )));
                }
            }

            Err(StatusCode::NOT_FOUND)
        };

        let service = redirect_service(
            &span,
            redacted_hash_clone,
            log_headers,
            log_ips,
            handler,
            state_clone,
            Some(host_domain_clone),
        );

        let signal_tx = signal_tx.clone();
        let close_rx = close_rx.clone();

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

    match mode {
        SecurityMode::Insecure => {
            async {
                tracing::debug!("starting apps");
                Box::pin(crate::server::apps::start(&server.apps_dir, &state)).await;
            }
            .instrument(span.clone())
            .await;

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
                    let rustls_config;

                    if provision == ProvisionMode::SelfSigned {
                        let cert_dir_path = cert_dir_path.as_ref();

                        ordinary_server_utils::generate_self_signed_loopback_certs(cert_dir_path)?;

                        rustls_config = rustls_server_config_from_paths(
                            cert_dir_path.join("key.pem"),
                            cert_dir_path.join("crt.pem"),
                        )?;
                    } else if let Some((key_path, cert_path)) =
                        server.config.tls_key_and_cert_paths()
                    {
                        rustls_config = rustls_server_config_from_paths(key_path, cert_path)?;
                    } else {
                        bail!("no valid cert configuration");
                    }

                    async {
                        tracing::debug!("starting apps");
                        Box::pin(crate::server::apps::start(&server.apps_dir, &state)).await;
                    }
                    .instrument(span.clone())
                    .await;

                    let listener_span = get_listener_span(&span, &local_addr, &ListenerProto::Tcp);

                    listener_span.in_scope(|| {
                        tracing::info!(%provision, "listening");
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
                    let contacts = server
                        .config
                        .contacts
                        .clone()
                        .unwrap_or_default()
                        .iter()
                        .map(|c| format!("mailto:{c}"))
                        .collect::<Vec<String>>();

                    let (acme_state, challenge_rustls_config, default_rustls_config) =
                        build_lets_encrypt_tls(
                            cert_dir_path,
                            &provision,
                            std::slice::from_ref(&server.config.domain),
                            contacts,
                        )?;

                    let host_domain_clone = server.config.domain.clone();
                    let span_clone = span.clone();

                    let acme_span = span_clone.in_scope(|| {
                        tracing::info_span!(
                            "acme",
                            domain = %host_domain_clone,
                            %provision,
                        )
                    });

                    async {
                        tracing::debug!("starting apps");
                        Box::pin(crate::server::apps::start(&server.apps_dir, &state)).await;
                    }
                    .instrument(span.clone())
                    .await;

                    ordinary_server_utils::acme_task(
                        acme_span.clone(),
                        acme_state,
                        signal_tx.clone(),
                        None,
                    );

                    let port = local_addr.port();

                    let listener_span =
                        get_listener_span(&span_clone, &local_addr, &ListenerProto::Tcp);

                    listener_span.in_scope(|| {
                        tracing::info!(
                            %provision,
                            "listening"
                        );
                    });

                    let host_domain = Arc::new(server.config.domain.clone());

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

                        let tower_service = service.clone();

                        let challenge_rustls_config = challenge_rustls_config.clone();
                        let default_rustls_config = default_rustls_config.clone();

                        let host_domain = host_domain.clone();
                        let servers = server.servers.clone();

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

                            let conn_span = get_conn_span(
                                log_ips,
                                &listener_span,
                                Some(&addr),
                                Some(&start_handshake.client_hello()),
                            );

                            let conn_span_clone = conn_span.clone();

                            async {
                                if let Some(sni) = start_handshake.client_hello().server_name() {
                                    if sni == *host_domain {
                                        handle_tls_handshake(
                                            port,
                                            conn_span_clone,
                                            start_handshake,
                                            ConnectionKind::Http(tower_service),
                                            addr,
                                            Some(challenge_rustls_config),
                                            default_rustls_config,
                                            &signal_tx,
                                            &close_rx,
                                            None,
                                            deadline,
                                        )
                                        .await;
                                    } else {
                                        let servers = servers.0.read().await;

                                        if let Some(server) =
                                            servers.get(&0).and_then(|map| map.get(sni))
                                        {
                                            match server {
                                                Server::App(app) => {
                                                    let conn_span = get_conn_span(
                                                        app.app.log_ips,
                                                        &listener_span,
                                                        Some(&addr),
                                                        Some(&start_handshake.client_hello()),
                                                    );

                                                    if let Err(err) = app.stream_tx.send((
                                                        start_handshake,
                                                        addr,
                                                        port,
                                                        conn_span,
                                                        deadline,
                                                    )) {
                                                        tracing::error!(%err, "handoff");
                                                    }
                                                }
                                                Server::HttpProxy(proxy) => {
                                                    let mut terminate_rx_clone =
                                                        proxy.terminate_rx.clone();

                                                    let (
                                                        challenge_rustls_config,
                                                        default_rustls_config,
                                                    ) = if let Some(challenge_rustls_config) =
                                                        &proxy.acme_config
                                                        && let Some(default_rustls_config) =
                                                            &proxy.server_config
                                                    {
                                                        (
                                                            challenge_rustls_config.clone(),
                                                            default_rustls_config.clone(),
                                                        )
                                                    } else {
                                                        (
                                                            challenge_rustls_config,
                                                            default_rustls_config,
                                                        )
                                                    };

                                                    handle_tls_handshake(
                                                        port,
                                                        conn_span_clone,
                                                        start_handshake,
                                                        ConnectionKind::Http(proxy.service.clone()),
                                                        addr,
                                                        Some(challenge_rustls_config),
                                                        default_rustls_config,
                                                        &signal_tx,
                                                        &close_rx,
                                                        Some(&mut terminate_rx_clone),
                                                        deadline,
                                                    )
                                                    .await;
                                                }
                                                Server::TcpProxy(proxied_addr) => {
                                                    handle_tls_handshake(
                                                        port,
                                                        conn_span_clone,
                                                        start_handshake,
                                                        ConnectionKind::Tcp(*proxied_addr),
                                                        addr,
                                                        Some(challenge_rustls_config),
                                                        default_rustls_config,
                                                        &signal_tx,
                                                        &close_rx,
                                                        None, // todo: pass terminate_rx for associated app
                                                        deadline,
                                                    )
                                                    .await;
                                                }
                                                Server::Host(_) => unreachable!(),
                                            }
                                        } else {
                                            tracing::warn!("no match");
                                        }
                                    }
                                } else {
                                    let conn_span =
                                        get_conn_span(log_ips, &listener_span, Some(&addr), None);

                                    conn_span.in_scope(|| {
                                        tracing::warn!("no sni");
                                    });
                                }
                            }
                            .instrument(conn_span)
                            .await;
                        });
                    }
                }
            }

            drop(listener);
        }
    }

    {
        let mut close_rx_lock = state.close_rx.write();
        *close_rx_lock = None;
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
