// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::{OrdinaryAppServer, ops};
use axum::Router;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::Redirect;
use axum::routing::get;
use hashbrown::HashSet;
use ordinary_server_utils::metrics::setup_metrics;
use ordinary_server_utils::middleware::{ServiceKind, apply_common_middleware};
use ordinary_server_utils::tcp::serve_for_listener;
use ordinary_server_utils::{
    NODE_ID, ORDINARYD_SEMVER, SecurityMode, WrappedRedactedHashingAlg, get_host_fwd,
    redirect_service, start_insecure_service,
};
use rustc_hash::FxHashMap;
use rustls_acme::AcmeState;
use std::net::Ipv6Addr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::sync::watch::Receiver;

pub struct Listener {
    pub listener: TcpListener,
    pub domains: Vec<String>,
    pub is_http: bool,
}
pub type TcpListeners = FxHashMap<u16, Listener>;

impl OrdinaryAppServer {
    #[expect(clippy::too_many_lines, clippy::too_many_arguments)]
    pub async fn start<F>(
        &self,
        host: Option<&str>,
        listeners: TcpListeners,
        redirect_listener: Option<TcpListener>,
        mode: SecurityMode,
        signal: fn() -> F,
        terminate_rx: Option<Receiver<bool>>,
        skip_metrics: bool,
        acme_states: Vec<Option<(AcmeState<std::io::Error>, Vec<String>)>>,
    ) -> anyhow::Result<()>
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let span = tracing::info_span!("ordinaryd", version = %*ORDINARYD_SEMVER, node = %*NODE_ID, pid = std::process::id());
        let span_clone = span.clone();

        let server = self;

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

        {
            let mut signal_tx_lock = self.state.signal_tx.write();
            *signal_tx_lock = Some(signal_tx.clone());

            let mut close_rx_lock = self.state.close_rx.write();
            *close_rx_lock = Some(close_rx.clone());

            let mut terminate_rx_lock = self.state.terminate_rx.write();
            (*terminate_rx_lock).clone_from(&terminate_rx);
        }

        let signal_span = span.clone();

        let signal_tx_clone = self.state.signal_tx.clone();

        tokio::spawn(async move {
            signal().await;

            signal_span.in_scope(|| {
                tracing::warn!("graceful shutdown");
            });

            {
                let mut signal_tx_lock = signal_tx_clone.write();
                *signal_tx_lock = None;
            }

            drop(signal_rx);
        });

        if !skip_metrics
            && let Some(metrics) = &server.config.metrics
            && let Some(metrics_port) = &metrics.port
        {
            {
                let mut lock = server.state.metrics.write();
                *lock = Some(setup_metrics(&span, signal_tx.clone())?);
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
                    tracing::error!(%err, file = %file!(), line = %line!(),  "server closed");
                }
            });
        }

        if let SecurityMode::Secure = mode
            && let Some(listener) = redirect_listener
        {
            let log_headers = server.log_headers;
            let domain = domain.clone();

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

            let signal_tx = signal_tx.clone();
            let close_rx = close_rx.clone();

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
                    tracing::error!(%err,file = %file!(), line = %line!(),  "server closed");
                }
            });
        }

        let tls_config = server.config.app_tls(host).cloned();

        let is_secure = match mode {
            SecurityMode::Insecure => false,
            SecurityMode::Secure => true,
        };

        for (acme_state, domains) in acme_states.into_iter().flatten() {
            ordinary_server_utils::acme_task(
                &span,
                &domains,
                acme_state,
                &signal_tx,
                &close_rx,
                terminate_rx.clone(),
            );
        }

        let app_servers = server.servers.clone();

        let mut listeners_len = listeners.len();

        for (
            _port,
            Listener {
                listener, is_http, ..
            },
        ) in listeners
        {
            listeners_len -= 1;
            let is_last = listeners_len == 0;

            let signal_tx = signal_tx.clone();
            let close_rx = close_rx.clone();

            let span = span.clone();

            let tls_config = tls_config.clone();
            let app_servers = app_servers.clone();

            if is_last {
                serve_for_listener(
                    &app_servers,
                    &listener,
                    is_secure,
                    &span,
                    log_ips,
                    &signal_tx,
                    &close_rx,
                    tls_config.is_some(),
                    is_http,
                )
                .await?;
            } else {
                tokio::spawn(async move {
                    if let Err(err) = serve_for_listener(
                        &app_servers,
                        &listener,
                        is_secure,
                        &span,
                        log_ips,
                        &signal_tx,
                        &close_rx,
                        tls_config.is_some(),
                        is_http,
                    )
                    .await
                    {
                        tracing::error!(%err, file = %file!(), line = %line!());
                    }
                });
            }
        }

        {
            let mut signal_tx_write = self.state.signal_tx.write();
            let mut close_rx_write = self.state.close_rx.write();
            let mut terminate_rx_write = self.state.terminate_rx.write();

            *signal_tx_write = None;
            *close_rx_write = None;
            *terminate_rx_write = None;
        }

        drop(close_rx);

        span.in_scope(|| {
            tracing::warn!(
                tasks = close_tx.receiver_count(),
                owned_by = %domain,
                "waiting on",
            );
        });

        close_tx.closed().await;

        Ok(())
    }
}
