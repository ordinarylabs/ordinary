// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::{OrdinaryAppRouter, OrdinaryAppServerState, Server, Servers};
use axum::Router;
use axum::extract::{Request, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::{Method, StatusCode};
use axum::response::IntoResponse;
use axum::routing::any;
use ordinary_config::OrdinaryAppConfig;
use ordinary_server_utils::headers::{get_request_headers_for_forward, log_request, log_response};
use ordinary_server_utils::middleware::{ServiceKind, apply_common_middleware};
use ordinary_server_utils::response::get_response_for_forwarded;
use ordinary_server_utils::tls::get_tls_components;
use ordinary_server_utils::{LatencyDisplay, WrappedRedactedHashingAlg};
use rustc_hash::FxHashMap;
use rustls_acme::AcmeState;
use std::net::SocketAddr;
use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Instant;
use tracing::{Instrument, Span};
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
                                [(CONTENT_TYPE, "text/html")],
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

#[expect(clippy::too_many_arguments)]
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
) -> impl IntoResponse {
    let start = Instant::now();

    let via_domain = host_domain.unwrap_or(proxy_domain);
    let method = req.method().clone();
    let headers = get_request_headers_for_forward(&req, forwarded_by, forwarded_proto, via_domain);

    let req = {
        match uri.parse::<Url>() {
            Ok(uri) => {
                if matches!(method, Method::POST | Method::PUT | Method::PATCH) {
                    let mut out_req = reqwest::Request::new(method, uri);

                    *out_req.body_mut() = Some(reqwest::Body::wrap_stream(
                        sync_wrapper::SyncStream::new(req.into_body().into_data_stream()),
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

    let url = req.url();

    let span = tracing::info_span!(
        "fwd",
        by = %forwarded_by,
        host = url.host().map(display),
        method = %req.method(),
        path = %url.path(),
        query = url.query().map(display),
    );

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
                tracing::error!(%err, file = %file!(), line = %line!());
                StatusCode::BAD_REQUEST.into_response()
            }
        }
    }
    .instrument(span)
    .await
}
