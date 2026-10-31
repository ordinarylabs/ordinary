// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::get_mapped_ip_for_addr;
use crate::metrics::base_labels;
use axum::extract::ConnectInfo;
use axum::http::Request;
use axum::{Extension, Router};
use futures_util::FutureExt;
use hyper::body::Incoming;
use hyper_util::rt::{TokioExecutor, TokioIo};
use metrics::Gauge;
use rustls_acme::rustls::ServerConfig;
use rustls_acme::rustls::server::{Acceptor, ClientHello};
use std::fmt;
use std::fmt::{Display, Formatter};
use std::net::SocketAddr;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, copy_bidirectional};
use tokio::net::TcpStream;
use tokio::sync::watch::{Receiver, Sender};
use tokio_rustls::server::TlsStream;
use tokio_rustls::{LazyConfigAcceptor, StartHandshake};
use tower::{Layer, Service, ServiceBuilder};
use tracing::Span;
use uuid::Uuid;

#[derive(Clone)]
pub struct Sni(pub String);
#[derive(Clone)]
pub struct Port(pub u16);
#[derive(Clone)]
pub struct ConnSpan(pub Span);

pub const ALPN_ACME_TLS_1_STR: &str = "acme-tls/1";
pub const ALPN_ACME_TLS_1: &[u8] = ALPN_ACME_TLS_1_STR.as_bytes();
pub const ALPN_H2_STR: &str = "h2";
pub const ALPN_H2: &[u8] = ALPN_H2_STR.as_bytes();
pub const ALPN_HTTP_1_1_STR: &str = "http/1.1";
pub const ALPN_HTTP_1_1: &[u8] = ALPN_HTTP_1_1_STR.as_bytes();

#[inline]
fn alpn_protocol_to_str(alpn_protocol: &[u8]) -> &'static str {
    match alpn_protocol {
        ALPN_ACME_TLS_1 => ALPN_ACME_TLS_1_STR,
        ALPN_HTTP_1_1 => ALPN_HTTP_1_1_STR,
        ALPN_H2 => ALPN_H2_STR,
        _ => "unknown",
    }
}

pub enum ConnectionKind {
    Http(Router),
    Tcp(SocketAddr),
}

#[expect(clippy::too_many_arguments)]
pub async fn handle_tls_handshake(
    port: u16,
    conn_span: Span,
    start_handshake: StartHandshake<TcpStream>,
    service_stream: ConnectionKind,
    remote_addr: SocketAddr,
    challenge_rustls_config: Option<Arc<ServerConfig>>,
    default_rustls_config: Arc<ServerConfig>,
    signal_tx: &Sender<()>,
    close_rx: &Receiver<()>,
    terminate_rx: Option<&mut Receiver<bool>>,
    deadline: tokio::time::Instant,
) {
    let labels = base_labels(&[("port", port.to_string())]);

    metrics::counter!("tcp_connections_total", &labels).increment(1);

    let connections_gauge = metrics::gauge!("tcp_connections_open", &labels);
    connections_gauge.increment(1.0);

    scopeguard::defer!(
        connections_gauge.decrement(1.0);
    );

    if let Some(challenge_rustls_config) = challenge_rustls_config
        && start_handshake
            .client_hello()
            .alpn()
            .into_iter()
            .flatten()
            .eq([ALPN_ACME_TLS_1])
    {
        let Some(mut tls_stream) =
            timeout_into_tls_stream(start_handshake, deadline, challenge_rustls_config).await
        else {
            return;
        };

        let (_sni, _sni_string, tls_connections_open) =
            instrument_tls_connection(port, &mut tls_stream);

        scopeguard::defer!(
            tls_connections_open.decrement(1.0);
        );

        if let Err(err) = tls_stream.shutdown().await {
            tracing::error!(%err, "shutdown");
        }
    } else {
        let Some(mut tls_stream) =
            timeout_into_tls_stream(start_handshake, deadline, default_rustls_config).await
        else {
            return;
        };

        let (sni, sni_string, tls_connections_open) =
            instrument_tls_connection(port, &mut tls_stream);

        scopeguard::defer!(
            tls_connections_open.decrement(1.0);
        );

        let sni = if sni.is_none() {
            None
        } else {
            Some(sni_string)
        };

        match service_stream {
            ConnectionKind::Http(tower_service) => {
                handle_stream_for_tower(
                    port,
                    conn_span,
                    sni,
                    tower_service,
                    remote_addr,
                    TokioIo::new(tls_stream),
                    signal_tx,
                    close_rx,
                    terminate_rx,
                )
                .await;
            }
            ConnectionKind::Tcp(proxied_addr) => {
                handle_stream_for_tcp_proxy(
                    &mut tls_stream,
                    proxied_addr,
                    signal_tx,
                    close_rx,
                    terminate_rx,
                )
                .await;
            }
        }
    }
}

#[expect(clippy::too_many_arguments)]
#[inline]
pub async fn handle_stream_for_tower<I>(
    port: u16,
    conn_span: Span,
    sni: Option<String>,
    tower_service: Router,
    remote_addr: SocketAddr,
    stream: I,
    signal_tx: &Sender<()>,
    close_rx: &Receiver<()>,
    terminate_rx: Option<&mut Receiver<bool>>,
) where
    I: hyper::rt::Read + hyper::rt::Write + Unpin + Send + 'static,
{
    let hyper_service = hyper::service::service_fn(move |request: Request<Incoming>| {
        let mut tower_service = Extension(ConnectInfo(remote_addr)).layer(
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

#[inline]
pub async fn handle_stream_for_tcp_proxy<I>(
    stream: &mut I,
    proxied_addr: SocketAddr,
    signal_tx: &Sender<()>,
    close_rx: &Receiver<()>,
    terminate_rx: Option<&mut Receiver<bool>>,
) where
    I: AsyncRead + AsyncWrite + Unpin + ?Sized,
{
    // todo: determine a better (configurable?) timeout
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);

    let mut proxied =
        match tokio::time::timeout_at(deadline, TcpStream::connect(proxied_addr)).await {
            Ok(Ok(stream)) => stream,
            Ok(Err(err)) => {
                tracing::error!(%err, "failed");
                return;
            }
            Err(elapsed) => {
                tracing::warn!(%elapsed, "timeout");
                return;
            }
        };

    let signal_tx = signal_tx.clone();
    let close_rx = close_rx.clone();

    let mut signal_closed = pin!(signal_tx.closed().fuse());

    // todo: handle when the target is using TLS? will need to be set in config
    let bridge = copy_bidirectional(stream, &mut proxied);

    if let Some(terminate_rx) = terminate_rx {
        tokio::select! {
            result = bridge => {
                match result {
                    Ok((to, from)) => tracing::info!(to, from, "closed"),
                    Err(err) => tracing::warn!(%err, "connection"),
                }
            }
            () = &mut signal_closed => {
                tracing::warn!("shutdown");
            }
            _ = terminate_rx.changed() => {
                tracing::warn!("shutdown");
            }
        }
    } else {
        tokio::select! {
            result = bridge => {
                match result {
                    Ok((to, from)) => tracing::info!(to, from, "closed"),
                    Err(err) => tracing::warn!(%err, "connection"),
                }
            }
            () = &mut signal_closed => {
                tracing::warn!("shutdown");
            }
        }
    }

    drop(close_rx);
}

#[inline]
fn instrument_tls_connection(
    port: u16,
    tls_stream: &mut TlsStream<TcpStream>,
) -> (Option<&str>, String, Gauge) {
    let tls_stream_ref = tls_stream.get_ref();

    let alpn_str = tls_stream_ref.1.alpn_protocol().map(alpn_protocol_to_str);
    let alpn = alpn_str.map(tracing::field::display);

    let version_str = tls_stream_ref
        .1
        .protocol_version()
        .and_then(|version| version.as_str());
    let version = version_str.map(tracing::field::display);

    if let Some(cs) = tls_stream.get_ref().1.negotiated_cipher_suite() {
        tracing::info!(alpn, version, suite = ?cs.suite(), "opened");
    } else {
        tracing::info!(alpn, version, "opened");
    }

    let sni = tls_stream_ref.1.server_name();
    let sni_string = sni.unwrap_or("none").to_string();

    let labels = base_labels(&[
        ("sni", sni_string.clone()),
        ("port", port.to_string()),
        ("alpn", alpn_str.unwrap_or_default().to_string()),
        ("version", version_str.unwrap_or_default().to_string()),
    ]);

    metrics::counter!("tls_connections_total", &labels).increment(1);

    let tls_connections_open = metrics::gauge!("tls_connections_open", &labels);
    tls_connections_open.increment(1.0);
    (sni, sni_string, tls_connections_open)
}

#[inline]
async fn timeout_into_tls_stream(
    start_handshake: StartHandshake<TcpStream>,
    deadline: tokio::time::Instant,
    challenge_rustls_config: Arc<ServerConfig>,
) -> Option<TlsStream<TcpStream>> {
    match tokio::time::timeout_at(
        deadline,
        start_handshake.into_stream(challenge_rustls_config),
    )
    .await
    {
        Ok(Ok(stream)) => Some(stream),
        Ok(Err(err)) => {
            tracing::error!(%err, "handshake");
            None
        }
        Err(elapsed) => {
            tracing::warn!(%elapsed, "timeout");
            None
        }
    }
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
        let conn_span = get_conn_span(log_ips, listener_span, Some(addr), None);

        conn_span.in_scope(|| {
            tracing::warn!("timeout");
        });

        return Err(NullError);
    };

    let start_handshake = match stream {
        Ok(start_handshake) => start_handshake,
        Err(err) => {
            let conn_span = get_conn_span(log_ips, listener_span, Some(addr), None);

            conn_span.in_scope(|| {
                tracing::warn!(%err, "accept");
            });

            return Err(NullError);
        }
    };
    Ok((deadline, start_handshake))
}
