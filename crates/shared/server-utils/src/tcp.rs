// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::get_mapped_ip_for_addr;
use axum::extract::ConnectInfo;
use axum::http::Request;
use axum::{Extension, Router};
use futures_util::FutureExt;
use hyper::body::Incoming;
use hyper_util::rt::{TokioExecutor, TokioIo};
use rustls_acme::is_tls_alpn_challenge;
use rustls_acme::rustls::ServerConfig;
use rustls_acme::rustls::server::{Acceptor, ClientHello};
use std::fmt;
use std::fmt::{Display, Formatter};
use std::net::SocketAddr;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::sync::watch::{Receiver, Sender};
use tokio_rustls::server::TlsStream;
use tokio_rustls::{LazyConfigAcceptor, StartHandshake};
use tower::{Layer, Service, ServiceBuilder};
use tracing::{Instrument, Span};
use uuid::Uuid;

#[derive(Clone)]
pub struct Sni(pub String);
#[derive(Clone)]
pub struct Port(pub u16);
#[derive(Clone)]
pub struct ConnSpan(pub Span);

#[expect(clippy::too_many_arguments)]
#[inline]
pub async fn handle_stream(
    port: u16,
    conn_span: Span,
    sni: Option<String>,
    tower_service: Router,
    addr: SocketAddr,
    stream: TokioIo<TlsStream<TcpStream>>,
    signal_tx: &Sender<()>,
    close_rx: &Receiver<()>,
    terminate_rx: Option<&mut Receiver<bool>>,
) {
    let hyper_service = hyper::service::service_fn(move |request: Request<Incoming>| {
        let mut tower_service = Extension(ConnectInfo(addr)).layer(
            tower_service.clone().layer(
                ServiceBuilder::new()
                    .layer(Extension(Port(port)))
                    .layer(Extension(ConnSpan(conn_span.clone())))
                    .option_layer(sni.clone().map(|sni| Extension(Sni(sni)))),
            ),
        );
        tower_service.call(request)
    });

    let mut builder = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new());
    builder.http2().enable_connect_protocol();

    let signal_tx = signal_tx.clone();
    let close_rx = close_rx.clone();

    let mut conn = pin!(builder.serve_connection_with_upgrades(stream, hyper_service));
    let mut signal_closed = pin!(signal_tx.closed().fuse());

    if let Some(terminate_rx) = terminate_rx {
        loop {
            tokio::select! {
                result = conn.as_mut() => {
                    match result {
                        Ok(()) => tracing::info!("closed"),
                        Err(err) => tracing::warn!(%err, "connection"),
                    }

                    break;
                }
                () = &mut signal_closed => {
                    tracing::warn!("shutdown");
                    conn.as_mut().graceful_shutdown();
                }
                _ = terminate_rx.changed() => {
                    tracing::warn!("shutdown");
                    conn.as_mut().graceful_shutdown();
                }
            }
        }
    } else {
        loop {
            tokio::select! {
                result = conn.as_mut() => {
                    match result {
                        Ok(()) => tracing::info!("closed"),
                        Err(err) => tracing::warn!(%err, "connection"),
                    }

                    break;
                }
                () = &mut signal_closed => {
                    tracing::warn!("shutdown");
                    conn.as_mut().graceful_shutdown();
                }
            }
        }
    }
    drop(close_rx);
}

#[expect(clippy::too_many_arguments)]
pub async fn handle_tls_handshake(
    port: u16,
    conn_span: Span,
    acme_span: &Span,
    start_handshake: StartHandshake<TcpStream>,
    tower_service: Router,
    addr: SocketAddr,
    challenge_rustls_config: Option<Arc<ServerConfig>>,
    default_rustls_config: Arc<ServerConfig>,
    signal_tx: &Sender<()>,
    close_rx: &Receiver<()>,
    terminate_rx: Option<&mut Receiver<bool>>,
    deadline: tokio::time::Instant,
) -> anyhow::Result<()> {
    let sni = start_handshake
        .client_hello()
        .server_name()
        .map(ToString::to_string);

    let labels = [
        ("sni", sni.clone().unwrap_or_default()),
        ("port", port.to_string()),
    ];

    let connections_gauge = metrics::gauge!("tcp_connections_total", &labels);
    connections_gauge.increment(1.0);

    scopeguard::defer!(
        connections_gauge.decrement(1.0);
    );

    if let Some(challenge_rustls_config) = challenge_rustls_config
        && is_tls_alpn_challenge(&start_handshake.client_hello())
    {
        async {
            tracing::info!(evt = %"validation", "TLS-ALPN-01");

            let mut tls = tokio::time::timeout_at(
                deadline,
                start_handshake.into_stream(challenge_rustls_config),
            )
            .await??;

            tls.shutdown().await?;

            anyhow::Ok(())
        }
        .instrument(acme_span.clone())
        .await?;
    } else {
        let as_stream =
            tokio::time::timeout_at(deadline, start_handshake.into_stream(default_rustls_config))
                .await??;

        if let Some(cs) = as_stream.get_ref().1.negotiated_cipher_suite() {
            tracing::info!(suite = ?cs.suite(), "opened");
        } else {
            tracing::info!("opened");
        }

        let stream = TokioIo::new(as_stream);

        handle_stream(
            port,
            conn_span,
            sni,
            tower_service,
            addr,
            stream,
            signal_tx,
            close_rx,
            terminate_rx,
        )
        .await;
    }

    Ok(())
}

pub enum ListenerProto {
    Tcp,
}

impl Display for ListenerProto {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tcp => write!(f, "tcp"),
        }
    }
}

#[must_use]
#[inline]
pub fn get_listener_span(
    server_span: &Span,
    local_addr: &SocketAddr,
    proto: &ListenerProto,
) -> Span {
    server_span.in_scope(
        || tracing::info_span!("listener", %proto, ip = %local_addr.ip(), port = local_addr.port()),
    )
}

#[must_use]
#[inline]
pub fn get_conn_span(
    log_ips: bool,
    listener_span: &Span,
    addr: Option<&SocketAddr>,
    client_hello: Option<&ClientHello>,
) -> Span {
    listener_span.in_scope(|| {
        let sni = client_hello.and_then(|ch| ch.server_name().map(tracing::field::display));

        if log_ips
            && let Some((ip, port)) = addr.map(|addr| (get_mapped_ip_for_addr(addr), addr.port()))
        {
            tracing::info_span!("conn", id = %Uuid::new_v4(), sni, ip = %ip, port = port)
        } else {
            tracing::info_span!("conn", id = %Uuid::new_v4(), sni)
        }
    })
}

#[derive(thiserror::Error, Debug)]
pub struct NullError;

impl Display for NullError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "null")
    }
}

#[inline]
pub async fn get_handshake_and_deadline(
    log_ips: bool,
    cnx: TcpStream,
    addr: &SocketAddr,
    listener_span: &Span,
) -> Result<(tokio::time::Instant, StartHandshake<TcpStream>), NullError> {
    // todo: determine a better timeout
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);

    let Ok(stream) =
        tokio::time::timeout_at(deadline, LazyConfigAcceptor::new(Acceptor::default(), cnx)).await
    else {
        let tls_span = get_conn_span(log_ips, listener_span, Some(addr), None);

        tls_span.in_scope(|| {
            tracing::warn!("timeout");
        });

        return Err(NullError);
    };

    let start_handshake = match stream {
        Ok(start_handshake) => start_handshake,
        Err(err) => {
            let tls_span = get_conn_span(log_ips, listener_span, Some(addr), None);

            tls_span.in_scope(|| {
                tracing::warn!(%err, "accept");
            });

            return Err(NullError);
        }
    };
    Ok((deadline, start_handshake))
}
