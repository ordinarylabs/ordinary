// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::{OrdinaryAppRouter, OrdinaryAppServerState, Server, Servers};
use axum::extract::ws::WebSocket;
use axum::extract::{FromRequestParts, MatchedPath, Request, State, WebSocketUpgrade};
use axum::http::header::CONTENT_TYPE;
use axum::http::{Method, Response, StatusCode};
use axum::response::IntoResponse;
use axum::routing::any;
use axum::{Error, Router};
use futures_util::FutureExt;
use futures_util::stream::SplitSink;
use futures_util::{SinkExt, StreamExt};
use ordinary_config::OrdinaryAppConfig;
use ordinary_server_utils::headers::{get_request_headers_for_forward, log_request, log_response};
use ordinary_server_utils::metrics::ws_metrics;
use ordinary_server_utils::middleware::{DomainExt, ServiceKind, apply_common_middleware};
use ordinary_server_utils::response::get_response_for_forwarded;
use ordinary_server_utils::tcp::Port;
use ordinary_server_utils::tls::get_tls_components;
use ordinary_server_utils::{LatencyDisplay, WrappedRedactedHashingAlg, get_http_version_str};
use rustc_hash::FxHashMap;
use rustls_acme::AcmeState;
use std::net::SocketAddr;
use std::path::Path;
use std::pin::pin;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Instant;
use tokio::net::TcpStream;
use tokio_tungstenite::MaybeTlsStream;
use tokio_tungstenite::{WebSocketStream, connect_async};
use tracing::{Instrument, Span};
use tungstenite::client::IntoClientRequest;
use url::Url;
use uuid::Uuid;

type ProxyComponents = (
    Servers,
    OrdinaryAppRouter,
    Vec<Option<(AcmeState<std::io::Error>, Vec<String>)>>,
);

#[expect(clippy::too_many_lines, clippy::too_many_arguments)]
pub fn setup_services(
    secure: bool,
    log_headers: bool,
    log_ips: bool,
    server_span: Option<&Span>,
    redacted_hash: &Arc<Option<WrappedRedactedHashingAlg>>,
    config: &Arc<OrdinaryAppConfig>,
    state: &Arc<OrdinaryAppServerState>,
    host_domain: Option<&str>,
    cert_dir_path: impl AsRef<Path>,
) -> anyhow::Result<ProxyComponents> {
    let mut proxy_routers = Servers(FxHashMap::default());
    let mut proxy_router = Router::new();
    let mut acme_states = vec![];

    if let Some(tcp_config) = &config.tcp
        && let Some(tcp_proxies) = &tcp_config.proxies
    {
        for tcp_proxy in tcp_proxies {
            // todo: DNS lookup for target if it can't be parsed into a socket addr and is a valid domain
            let socket_addr = SocketAddr::from_str(&tcp_proxy.target)?;

            let server = if let Some(tls_config) = &tcp_proxy.tls {
                let (server_tls, acme_tls, acme_state) = get_tls_components(
                    Some(&state.storage),
                    &cert_dir_path,
                    std::slice::from_ref(&tcp_proxy.domain),
                    tls_config,
                    config.acme_contacts(),
                )?;

                acme_states.push(acme_state);

                Server::TcpProxy {
                    addr: socket_addr,
                    acme_tls: Some(server_tls),
                    server_tls: acme_tls,
                }
            } else {
                Server::TcpProxy {
                    addr: socket_addr,
                    acme_tls: None,
                    server_tls: None,
                }
            };

            proxy_routers.insert(
                tcp_proxy.port,
                std::slice::from_ref(&tcp_proxy.domain),
                &server,
            );
        }
    }

    if let Some(http_config) = &config.http
        && let Some(proxy_configs) = &http_config.proxies
    {
        for proxy_config in proxy_configs {
            let forwarded_by = format!("_{}", Uuid::new_v4());
            let forwarded_proto = format!("http{}", if secure { "s" } else { "" });

            let parsed_target = Url::parse(&proxy_config.target)?;
            let target_base_has_no_path = parsed_target.path() == "/";

            let ws_scheme = if parsed_target.scheme() == "https" {
                "wss"
            } else {
                "ws"
            };

            let target_base = proxy_config.target.clone();

            let target_base_without_trailing_slash = match proxy_config.target.strip_suffix("/") {
                Some(t) => t.to_string(),
                None => proxy_config.target.clone(),
            };

            let target_base_without_trailing_slash_clone =
                target_base_without_trailing_slash.clone();

            if let Some(route) = &proxy_config.path {
                let mut path_router = Router::new();

                let proxy_domain = config.domain(host_domain)?;
                let proxy_domain_clone = proxy_domain.clone();
                let forwarded_by_clone = forwarded_by.clone();
                let forwarded_proto_clone = forwarded_proto.clone();
                let host_domain = host_domain.map(ToOwned::to_owned);
                let host_domain_clone = host_domain.clone();

                let proxy_domain_clone2 = proxy_domain.clone();
                let forwarded_by_clone2 = forwarded_by.clone();
                let forwarded_proto_clone2 = forwarded_proto.clone();
                let host_domain_clone2 = host_domain.clone();

                path_router = path_router.route(
                    route,
                    any(
                        async move |State(state): State<Arc<OrdinaryAppServerState>>,
                                    axum::extract::Path(path): axum::extract::Path<String>,
                                    req: Request| {
                            let uri = req.uri();

                            let query = uri.query();

                            let uri = match query {
                                Some(q) => {
                                    format!("{target_base_without_trailing_slash}/{path}?{q}")
                                }
                                None => format!("{target_base_without_trailing_slash}/{path}"),
                            };

                            send_proxy_req(
                                &state,
                                req,
                                &uri,
                                &forwarded_by_clone,
                                &forwarded_proto_clone,
                                state.log_headers,
                                state.log_ips,
                                state.redacted_hash.clone(),
                                &proxy_domain,
                                host_domain.as_deref(),
                                ws_scheme,
                            )
                            .await
                            .into_response()
                        },
                    ),
                );

                if let Some(route) = route.clone().strip_suffix("{*path}") {
                    path_router = path_router.route(
                        route,
                        any(
                            async move |State(state): State<Arc<OrdinaryAppServerState>>,
                                        req: Request| {
                                let uri = req.uri();

                                let query = uri.query();

                                let uri = match query {
                                    Some(q) => {
                                        if target_base_has_no_path {
                                            format!(
                                                "{target_base_without_trailing_slash_clone}/?{q}"
                                            )
                                        } else {
                                            format!("{target_base}?{q}")
                                        }
                                    }
                                    None => target_base,
                                };

                                send_proxy_req(
                                    &state,
                                    req,
                                    &uri,
                                    &forwarded_by,
                                    &forwarded_proto,
                                    state.log_headers,
                                    state.log_ips,
                                    state.redacted_hash.clone(),
                                    &proxy_domain_clone,
                                    host_domain_clone.as_deref(),
                                    ws_scheme,
                                )
                                .await
                                .into_response()
                            },
                        ),
                    );
                }

                if let Some(names) = &proxy_config.middlewares {
                    path_router = crate::server::middleware::apply_custom_to_router(
                        path_router,
                        config,
                        state,
                        names,
                        proxy_domain_clone2,
                        forwarded_by_clone2,
                        forwarded_proto_clone2,
                        host_domain_clone2.as_deref(),
                    );
                }

                proxy_router = proxy_router.merge(path_router);
            } else if let Some(proxy_domain) = &proxy_config.domain {
                let domain = proxy_domain.clone();
                let proxy_domain_clone = domain.clone();
                let host_domain = host_domain.map(ToOwned::to_owned);

                let forwarded_by_clone = forwarded_by.clone();
                let forwarded_proto_clone = forwarded_proto.clone();
                let proxy_domain_clone2 = domain.clone();
                let host_domain_clone = host_domain.clone();
                let host_domain_clone2 = host_domain.clone();

                let redacted_hash = redacted_hash.clone();

                let mut proxy_service = Router::new().fallback(
                    async move |State(state): State<Arc<OrdinaryAppServerState>>, req: Request| {
                        if *state.is_killed.read() {
                            return (
                                StatusCode::SERVICE_UNAVAILABLE,
                                [(CONTENT_TYPE, mime::TEXT_HTML_UTF_8.as_ref())],
                                "<h1>503 Service Unavailable</h1>",
                            )
                                .into_response();
                        }

                        let src_uri = req.uri();

                        let path_and_query = src_uri
                            .path_and_query()
                            .map_or(src_uri.path(), |pq| pq.as_str());

                        let target_uri =
                            format!("{target_base_without_trailing_slash}{path_and_query}");

                        send_proxy_req(
                            &state,
                            req,
                            &target_uri,
                            &forwarded_by,
                            &forwarded_proto,
                            state.log_headers,
                            state.log_ips,
                            state.redacted_hash.clone(),
                            &proxy_domain_clone,
                            host_domain.as_deref(),
                            ws_scheme,
                        )
                        .await
                        .into_response()
                    },
                );

                if let Some(names) = &proxy_config.middlewares {
                    proxy_service = crate::server::middleware::apply_custom_to_router(
                        proxy_service,
                        config,
                        state,
                        names,
                        proxy_domain_clone2,
                        forwarded_by_clone,
                        forwarded_proto_clone,
                        host_domain_clone.as_deref(),
                    );
                }

                let proxy_service = apply_common_middleware(
                    proxy_service,
                    state,
                    server_span,
                    Some(config.domain(host_domain_clone2.as_deref())?),
                    log_headers,
                    log_ips,
                    redacted_hash,
                    ServiceKind::Proxy,
                    None,
                );

                let port = proxy_config.port.unwrap_or_default();

                let server = if let Some(tls_config) = &proxy_config.tls {
                    let (server_tls, acme_tls, acme_state) = get_tls_components(
                        Some(&state.storage),
                        &cert_dir_path,
                        std::slice::from_ref(proxy_domain),
                        tls_config,
                        config.acme_contacts(),
                    )?;

                    acme_states.push(acme_state);

                    Server::HttpProxy {
                        service: Arc::new(proxy_service),
                        acme_tls: Some(server_tls),
                        server_tls: acme_tls,
                    }
                } else {
                    Server::HttpProxy {
                        service: Arc::new(proxy_service),
                        acme_tls: None,
                        server_tls: None,
                    }
                };

                proxy_routers.insert(port, std::slice::from_ref(proxy_domain), &server);
            }
        }
    }
    Ok((proxy_routers, proxy_router, acme_states))
}

#[expect(clippy::too_many_lines, clippy::too_many_arguments)]
async fn send_proxy_req(
    state: &Arc<OrdinaryAppServerState>,
    req: Request,
    uri: &str,
    forwarded_by: &str,
    forwarded_proto: &str,
    log_headers: bool,
    log_ips: bool,
    redacted_hash: Arc<Option<WrappedRedactedHashingAlg>>,
    proxy_domain: &str,
    host_domain: Option<&str>,
    ws_scheme: &str,
) -> impl IntoResponse {
    let start = Instant::now();

    let via_domain = host_domain.unwrap_or(proxy_domain);
    let method = req.method().clone();
    let version = req.version();
    let mut headers =
        get_request_headers_for_forward(&req, forwarded_by, forwarded_proto, via_domain);

    let domain_string = req
        .extensions()
        .get::<DomainExt>()
        .map_or("unknown", |de| de.0.as_str())
        .to_string();
    let port = req.extensions().get::<Port>().map_or(0, |port| port.0);
    let path_string = if let Some(matched_path) = req.extensions().get::<MatchedPath>() {
        matched_path.as_str().to_owned()
    } else {
        "unmatched".to_owned()
    };

    let (mut parts, body) = req.into_parts();

    let ws = WebSocketUpgrade::from_request_parts(&mut parts, &()).await;

    if let Ok(ws) = ws {
        let Ok(mut url) = uri.parse::<Url>() else {
            tracing::error!(file = %file!(), line = %line!(), "failed to parse url");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };

        if url.set_scheme(ws_scheme).is_err() {
            tracing::error!(file = %file!(), line = %line!(), "failed to change url scheme");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }

        let mut outbound_req = match url.as_str().into_client_request() {
            Ok(req) => req,
            Err(err) => {
                tracing::error!(%err, file = %file!(), line = %line!(), "failed to convert url to client req");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };

        let span = get_fwd_span(forwarded_by, &url, outbound_req.method());

        for (k, v) in outbound_req.headers() {
            headers.insert(k, v.clone());
        }

        *outbound_req.headers_mut() = headers;

        span.in_scope(|| {
            log_request(log_headers, log_ips, outbound_req.headers(), &redacted_hash);
        });

        let (stream, res) = match connect_async(outbound_req).await {
            Ok(ca) => ca,
            Err(err) => {
                return match err {
                    tungstenite::Error::Http(err) => {
                        let (parts, body) = err.into_parts();

                        let res = if let Some(body) = body {
                            Response::from_parts(parts, body.into())
                        } else {
                            Response::from_parts(parts, ().into())
                        };

                        let status = res.status().as_u16();
                        let latency = LatencyDisplay(start.elapsed().as_nanos() as f64);

                        span.in_scope(|| {
                            log_response(
                                status,
                                log_headers,
                                &redacted_hash,
                                &latency,
                                res.headers(),
                                res.version(),
                            );
                        });

                        res
                    }
                    tungstenite::Error::HttpFormat(err) => {
                        tracing::error!(%err, file = %file!(), line = %line!(), "failed to connect");
                        StatusCode::BAD_REQUEST.into_response()
                    }
                    _ => {
                        tracing::error!(%err, file = %file!(), line = %line!(), "failed to connect");
                        StatusCode::BAD_GATEWAY.into_response()
                    }
                };
            }
        };

        let status = res.status().as_u16();
        let latency = LatencyDisplay(start.elapsed().as_nanos() as f64);

        span.in_scope(|| {
            log_response(
                status,
                log_headers,
                &redacted_hash,
                &latency,
                res.headers(),
                res.version(),
            );
        });

        let (mut write, mut read) = stream.split();

        let version_string = get_http_version_str(version);
        let port_string = port.to_string();

        let span = tracing::info_span!("ws");

        let Some(signal_tx) = state.signal_tx.read().clone() else {
            tracing::error!(file = %file!(), line = %line!(), "signal_tx not set");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };

        let Some(close_rx) = state.close_rx.read().clone() else {
            tracing::error!(file = %file!(), line = %line!(), "close_rx not set");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };

        let mut terminate_rx = state.terminate_rx.read().clone();

        return ws.on_upgrade(move |mut ws| {
            async move {
                tracing::info!("connected");

                let connections_gauge = ws_metrics(domain_string, port_string, version_string.to_string(), path_string);

                scopeguard::defer!(
                    connections_gauge.decrement(1.0);
                );

                let mut signal_closed = pin!(signal_tx.closed().fuse());

                if let Some(terminate_rx) = terminate_rx.as_mut() {
                    loop {
                        tokio::select! {
                            res = ws.recv() => {
                                if let ControlFlow::Break = handle_incoming_ws_msg(res, &mut write, &start).await {
                                    break;
                                }
                            },
                            res = read.next() => {
                                if let ControlFlow::Break = handle_outgoing_ws_msg(res, &mut ws, &start).await {
                                    break;
                                }
                            }
                            () = &mut signal_closed => {
                                tracing::warn!("shutdown");
                                break;
                            }
                            _ = terminate_rx.changed() => {
                                tracing::warn!("terminated");
                            }
                        }
                    }
                } else {
                    loop {
                        tokio::select! {
                            res = ws.recv() => {
                                if let ControlFlow::Break = handle_incoming_ws_msg(res, &mut write, &start).await {
                                    break;
                                }
                            },
                            res = read.next() => {
                                if let ControlFlow::Break = handle_outgoing_ws_msg(res, &mut ws, &start).await {
                                    break;
                                }
                            }
                            () = &mut signal_closed => {
                                tracing::warn!("shutdown");
                                break;
                            }
                        }
                    }
                }

                drop(close_rx);
            }.instrument(span)
        });
    }

    let req = {
        match uri.parse::<Url>() {
            Ok(uri) => {
                if matches!(method, Method::POST | Method::PUT | Method::PATCH) {
                    let mut out_req = reqwest::Request::new(method, uri);

                    *out_req.body_mut() = Some(reqwest::Body::wrap_stream(
                        sync_wrapper::SyncStream::new(body.into_data_stream()),
                    ));
                    *out_req.headers_mut() = headers;

                    out_req
                } else {
                    let mut out_req = reqwest::Request::new(method, uri);
                    *out_req.headers_mut() = headers;

                    out_req
                }
            }
            Err(err) => {
                tracing::info_span!("fwd", %uri)
                    .in_scope(|| tracing::error!(%err, file = %file!(), line = %line!()));
                return StatusCode::BAD_REQUEST.into_response();
            }
        }
    };

    let span = get_fwd_span(forwarded_by, req.url(), req.method());

    async {
        log_request(log_headers, log_ips, req.headers(), &redacted_hash);

        match state.reqwest_client.execute(req).await {
            Ok(res) => {
                let status = res.status().as_u16();
                let latency = LatencyDisplay(start.elapsed().as_nanos() as f64);

                log_response(
                    status,
                    log_headers,
                    &redacted_hash,
                    &latency,
                    res.headers(),
                    res.version(),
                );

                get_response_for_forwarded(via_domain, res).into_response()
            }
            Err(err) => {
                if err.is_request() {
                    tracing::error!(%err, file = %file!(), line = %line!());
                    StatusCode::BAD_GATEWAY.into_response()
                } else if err.is_timeout() {
                    tracing::error!(%err, file = %file!(), line = %line!());
                    StatusCode::GATEWAY_TIMEOUT.into_response()
                } else {
                    tracing::error!(%err, file = %file!(), line = %line!());
                    StatusCode::BAD_REQUEST.into_response()
                }
            }
        }
    }
    .instrument(span)
    .await
}

#[inline]
fn get_fwd_span(forwarded_by: &str, url: &Url, method: &Method) -> Span {
    tracing::info_span!(
        "fwd",
        by = %forwarded_by,
        host = url.host().map(display),
        method = %method,
        path = %url.path(),
        query = url.query().map(display),
    )
}

enum ControlFlow {
    None,
    Break,
}

#[inline]
async fn handle_incoming_ws_msg(
    res: Option<Result<axum::extract::ws::Message, Error>>,
    write: &mut SplitSink<WebSocketStream<MaybeTlsStream<TcpStream>>, tungstenite::Message>,
    start: &Instant,
) -> ControlFlow {
    match res {
        Some(Ok(msg)) => {
            match msg {
                axum::extract::ws::Message::Text(msg) => {
                    tracing::info!(origin = %"downstream", size = %bytesize::ByteSize(msg.len() as u64).display().si_short(), "text");
                    let _ = write.send(tungstenite::Message::text(msg.as_str())).await;
                }
                axum::extract::ws::Message::Binary(msg) => {
                    tracing::info!(origin = %"downstream", size = %bytesize::ByteSize(msg.len() as u64).display().si_short(), "binary");
                    let _ = write.send(tungstenite::Message::binary(msg)).await;
                }
                axum::extract::ws::Message::Ping(msg) => {
                    tracing::info!(origin = %"downstream", size = %bytesize::ByteSize(msg.len() as u64).display().si_short(), "ping");
                }
                axum::extract::ws::Message::Pong(msg) => {
                    tracing::info!(origin = %"downstream", size = %bytesize::ByteSize(msg.len() as u64).display().si_short(), "pong");
                }
                axum::extract::ws::Message::Close(msg) => {
                    if let Some(msg) = msg {
                        tracing::info!(origin = %"downstream", size = %bytesize::ByteSize(msg.reason.len() as u64 + 2).display().si_short(), "close");
                    } else {
                        tracing::info!(origin = %"downstream", "close");
                    }
                }
            }

            ControlFlow::None
        }
        Some(Err(err)) => {
            let elapsed = LatencyDisplay(start.elapsed().as_nanos() as f64);
            tracing::warn!(origin = %"downstream", %err, %elapsed, "disconnected");

            ControlFlow::Break
        }
        None => {
            let elapsed = LatencyDisplay(start.elapsed().as_nanos() as f64);
            tracing::info!(origin = %"downstream", %elapsed, "disconnected");

            ControlFlow::Break
        }
    }
}

#[inline]
async fn handle_outgoing_ws_msg(
    res: Option<Result<tungstenite::Message, tungstenite::Error>>,
    ws: &mut WebSocket,
    start: &Instant,
) -> ControlFlow {
    match res {
        Some(Ok(msg)) => {
            match msg {
                tungstenite::Message::Text(msg) => {
                    tracing::info!(origin = %"upstream", size = %bytesize::ByteSize(msg.len() as u64).display().si_short(), "text");
                    let _ = ws
                        .send(axum::extract::ws::Message::text(msg.as_str()))
                        .await;
                }
                tungstenite::Message::Binary(msg) => {
                    tracing::info!(origin = %"upstream", size = %bytesize::ByteSize(msg.len() as u64).display().si_short(), "binary");
                    let _ = ws.send(axum::extract::ws::Message::binary(msg)).await;
                }
                tungstenite::Message::Ping(msg) => {
                    tracing::info!(origin = %"upstream", size = %bytesize::ByteSize(msg.len() as u64).display().si_short(), "ping");
                }
                tungstenite::Message::Pong(msg) => {
                    tracing::info!(origin = %"upstream", size = %bytesize::ByteSize(msg.len() as u64).display().si_short(), "pong");
                }
                tungstenite::Message::Close(msg) => {
                    if let Some(msg) = msg {
                        tracing::info!(origin = %"upstream", size = %bytesize::ByteSize(msg.reason.len() as u64 + 2).display().si_short(), "close");
                    } else {
                        tracing::info!(origin = %"upstream", "close");
                    }
                }
                tungstenite::Message::Frame(_) => {}
            }

            ControlFlow::None
        }
        Some(Err(err)) => {
            let elapsed = LatencyDisplay(start.elapsed().as_nanos() as f64);
            tracing::warn!(origin = %"upstream", %err, %elapsed, "disconnected");

            ControlFlow::Break
        }
        None => {
            let elapsed = LatencyDisplay(start.elapsed().as_nanos() as f64);
            tracing::info!(origin = %"upstream", %elapsed, "disconnected");

            ControlFlow::Break
        }
    }
}
