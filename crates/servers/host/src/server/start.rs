// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use super::router;
use crate::server::{OrdinaryHostServer, OrdinaryHostServerState, Server, ops};
use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::Redirect;
use axum::routing::get;
use ordinary_config::RedactedHashAlg;
use ordinary_server_utils::middleware::{ServiceKind, apply_common_middleware};
use ordinary_server_utils::tcp::serve_for_listener;
use ordinary_server_utils::tls::get_tls_components;
use ordinary_server_utils::{
    SERVER, SecurityMode, WrappedRedactedHashingAlg, get_host_fwd, redirect_service,
    start_insecure_service,
};
use std::net::Ipv6Addr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tracing::Span;

impl OrdinaryHostServer {
    #[expect(
        clippy::too_many_arguments,
        clippy::fn_params_excessive_bools,
        clippy::too_many_lines
    )]
    #[inline]
    pub async fn start<F>(
        &self,
        server_span: Span,
        mode: SecurityMode,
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
        https_port: u16,
        http_port: u16,
    ) -> anyhow::Result<()>
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let server = self;

        server_span.in_scope(|| {
            tracing::info!(server = %SERVER, "starting...");
        });

        let server_span_clone = server_span.clone();
        let server_span_clone2 = server_span.clone();

        let host_domain_clone = server.config.domain.clone();
        let host_domain_clone2 = server.config.domain.clone();
        let host_domain_clone3 = server.config.domain.clone();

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
            https_port,
            http_port,
        )
        .await?;

        let (server_tls, acme_tls, acme_state) = if let Some(tls_config) = &self.config.tls {
            let (server_tls, acme_tls, acme_state) = get_tls_components(
                Some(&state.storage),
                self.host_dir.join("certs"),
                std::slice::from_ref(&self.config.domain),
                tls_config,
                self.config.acme_contacts(),
            )?;

            (Some(server_tls), acme_tls, acme_state)
        } else {
            (None, None, None)
        };

        let port = &listener.local_addr()?.port();

        let host = Server::Host {
            service: Arc::new(service.clone()),
            acme_tls,
            server_tls,
        };

        state
            .servers
            .insert(*port, std::slice::from_ref(&host_domain_clone), &host)
            .await;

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

            let metrics_listener =
                TcpListener::bind((Ipv6Addr::UNSPECIFIED, *metrics_port)).await?;

            let signal_tx = signal_tx.clone();
            let close_rx = close_rx.clone();

            let span_clone = span.clone();

            tokio::spawn(async move {
                if let Err(err) = start_insecure_service(
                    &metrics_listener,
                    log_ips,
                    &signal_tx,
                    &close_rx,
                    &span_clone,
                    service,
                )
                .await
                {
                    tracing::error!(%err, file = %file!(), line = %line!(), "server closed");
                }
            });
        }

        if let SecurityMode::Secure = mode
            && let Some(listener) = redirect_listener
        {
            let host_domain = server.config.domain.clone();
            let host_domain_clone = host_domain.clone();

            let state_clone = state.clone();

            let redacted_hash_clone = redacted_hash.clone();

            let handler = async move |uri: Uri,
                                      headers: HeaderMap,
                                      State(state): State<Arc<OrdinaryHostServerState>>|
                        -> Result<Redirect, StatusCode> {
                // todo: handle loopback redirecting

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

            let span_clone = span.clone();

            tokio::spawn(async move {
                if let Err(err) = start_insecure_service(
                    &listener,
                    log_ips,
                    &signal_tx,
                    &close_rx,
                    &span_clone,
                    service,
                )
                .await
                {
                    tracing::error!(%err, file = %file!(), line = %line!(), "server closed");
                }
            });
        }

        let tls_config = server.config.tls.clone();

        let is_secure = match &mode {
            SecurityMode::Insecure => false,
            SecurityMode::Secure => true,
        };

        let apps_dir = server.apps_dir.clone();
        let state_clone = state.clone();

        tokio::spawn(async move {
            Box::pin(crate::server::apps::start(&apps_dir, &state_clone)).await;
        });

        if let Some((acme_state, domains)) = acme_state {
            ordinary_server_utils::acme_task(
                &span, &domains, acme_state, &signal_tx, &close_rx, None,
            );
        }

        serve_for_listener(
            &server.servers,
            &listener,
            is_secure,
            &span,
            log_ips,
            &signal_tx,
            &close_rx,
            tls_config.is_some(),
            true,
        )
        .await?;

        {
            let mut signal_tx_write = state.signal_tx.write();
            let mut close_rx_write = state.close_rx.write();

            *signal_tx_write = None;
            *close_rx_write = None;
        }

        drop(close_rx);

        span.in_scope(|| {
            tracing::warn!(
                tasks = close_tx.receiver_count(),
                owned_by = %host_domain_clone3,
                "waiting on",
            );
        });

        close_tx.closed().await;

        Ok(())
    }
}
