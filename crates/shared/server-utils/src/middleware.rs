// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::headers::{log_request, log_response};
#[cfg(tracing_unstable)]
use crate::json::JsonValuable;
use crate::metrics::metrics_middleware;
use crate::response::IsProxy;
use crate::tcp::{ConnSpan, Sni};
use crate::{
    CROSS_ORIGIN_EMBEDDER_POLICY, CROSS_ORIGIN_OPENER_POLICY, CROSS_ORIGIN_RESOURCE_POLICY,
    GMT_FORMAT, LatencyDisplay, SERVER, WrappedRedactedHashingAlg, X_CORRELATION_ID, X_REQUEST_ID,
    get_host_fwd, get_http_version_str, response_for_panic,
};
use ahash::AHasher;
use axum::Router;
use axum::body::HttpBody;
use axum::extract::Request;
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use base64::{Engine as B64Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use hyper::header::{LAST_MODIFIED, X_CONTENT_TYPE_OPTIONS};
use hyper::{HeaderMap, Version};
use ordinary_auth::oidc::reqwest::header::CONTENT_TYPE;
use ordinary_config::{HttpCache, HttpEtagAlgorithm, XXH3Variation};
use std::fmt::{Display, Formatter};
use std::hash::{BuildHasher, Hasher};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use time::UtcDateTime;
use tower::ServiceBuilder;
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::classify::ServerErrorsFailureClass;
use tower_http::compression::CompressionLayer;
use tower_http::decompression::RequestDecompressionLayer;
use tower_http::request_id::{
    MakeRequestUuid, PropagateRequestIdLayer, RequestId, SetRequestIdLayer,
};
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::trace::TraceLayer;
use tracing::Span;

#[derive(Clone, Debug)]
pub struct DomainExt(pub String);

#[derive(Clone, Debug)]
pub struct ViaHeader(pub String);

#[derive(Clone, Debug)]
pub struct HttpVersion(pub Version);

pub enum QueryFmt {
    String(String),
    #[cfg(tracing_unstable)]
    Value(JsonValuable),
}

impl QueryFmt {
    #[cfg(tracing_unstable)]
    #[must_use]
    pub fn trace_display(&self) -> valuable::Value<'_> {
        match self {
            Self::String(s) => tracing::field::valuable(s),
            #[cfg(tracing_unstable)]
            Self::Value(json) => tracing::field::valuable(json),
        }
    }

    #[cfg(not(tracing_unstable))]
    pub fn trace_display(&self) -> tracing::field::DebugValue<&String> {
        match self {
            Self::String(s) => tracing::field::debug(s),
        }
    }
}

#[derive(Clone)]
pub enum ServiceKind {
    App,
    Host,
    Redirect,
    Proxy,
    Metrics,
}

impl Display for ServiceKind {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::App => write!(f, "app"),
            Self::Host => write!(f, "host"),
            Self::Redirect => write!(f, "redirect"),
            Self::Proxy => write!(f, "proxy"),
            Self::Metrics => write!(f, "metrics"),
        }
    }
}

#[inline]
async fn domain_ext(mut req: Request, next: Next, domain: Arc<Option<String>>) -> Response {
    let domain = if let Some(domain) = &*domain {
        domain.as_str()
    } else {
        get_host_fwd(req.headers(), req.uri(), req.extensions().get::<Sni>()).unwrap_or("unknown")
    }
    .to_string();

    req.extensions_mut().insert(DomainExt(domain));

    next.run(req).await
}

#[inline]
async fn version_ext(req: Request, next: Next) -> Response {
    let version = req.version();

    let mut res = next.run(req).await;

    res.extensions_mut().insert(HttpVersion(version));

    res
}

#[expect(clippy::too_many_arguments, clippy::too_many_lines)]
pub fn apply_common_middleware<T>(
    router: Router<T>,
    state: &T,
    server_span: Option<&Span>,
    domain: Option<String>,
    log_headers: bool,
    log_ips: bool,
    redacted_hash: Arc<Option<WrappedRedactedHashingAlg>>,
    kind: ServiceKind,
    via_domain: Option<String>,
) -> Router
where
    T: Clone + Send + Sync + 'static,
{
    let server_span = server_span.map(|span| ConnSpan(span.to_owned()));
    let redacted_hash_clone = redacted_hash.clone();
    let domain = Arc::new(domain);
    let same_origin = HeaderValue::from_static("same-origin");
    let require_corp = HeaderValue::from_static("require-corp; report-to=\"coep\"");

    router
        .with_state(state.clone())
        .layer(
            ServiceBuilder::new()
                .layer(CatchPanicLayer::custom(response_for_panic))
                .layer(RequestDecompressionLayer::new())
                .layer(CompressionLayer::new()),
        )
        .layer(
            ServiceBuilder::new()
                .layer(SetRequestIdLayer::new(X_REQUEST_ID, MakeRequestUuid))
                .layer(ServiceBuilder::new().layer(axum::middleware::from_fn(
                    move |req: axum::http::Request<_>, next: Next| {
                        domain_ext(req, next, domain.clone())
                    },
                )))
                .layer(
                    TraceLayer::new_for_http()
                        .make_span_with(move |req: &axum::http::Request<_>| {
                            let mut conn_span = req.extensions().get::<ConnSpan>();

                            if conn_span.is_none() {
                                conn_span = server_span.as_ref();
                            }

                            let request_id = req.extensions().get::<RequestId>().and_then(|rid| {
                                rid.header_value()
                                    .to_str()
                                    .ok()
                                    .map(tracing::field::display)
                            });

                            let headers = req.headers();
                            let correlation_id = headers
                                .get(X_CORRELATION_ID)
                                .and_then(|cid| cid.to_str().ok().map(tracing::field::display));

                            let uri = req.uri();
                            let query = uri.query().map(tracing::field::display);

                            let domain = req
                                .extensions()
                                .get::<DomainExt>()
                                .map(|de| tracing::field::display(de.0.as_str()));

                            if let Some(conn_span) = conn_span {
                                conn_span.0.in_scope(|| {
                                    tracing::info_span!(
                                        "server",
                                        %kind,
                                        rid = request_id,
                                        cid = correlation_id,
                                        domain,
                                        method = %req.method(),
                                        path = %uri.path(),
                                        query,
                                    )
                                })
                            } else {
                                tracing::info_span!(
                                    "server",
                                    %kind,
                                    rid = request_id,
                                    cid = correlation_id,
                                    domain,
                                    method = %req.method(),
                                    path = %uri.path(),
                                    query,
                                )
                            }
                        })
                        .on_request(move |req: &axum::http::Request<_>, _: &Span| {
                            log_request(log_headers, log_ips, req.headers(), &redacted_hash);
                        })
                        .on_response(move |res: &Response<_>, latency: Duration, _: &Span| {
                            let status = res.status().as_u16();
                            let latency = LatencyDisplay(latency.as_nanos() as f64);

                            let version = if let Some(version) =
                                res.extensions().get::<HttpVersion>().map(|v| v.0)
                            {
                                version
                            } else {
                                res.version()
                            };

                            log_response(
                                status,
                                log_headers,
                                &redacted_hash_clone,
                                &latency,
                                res.headers(),
                                version,
                            );
                        })
                        .on_failure(|error: ServerErrorsFailureClass, _: Duration, _: &Span| {
                            tracing::error!(
                                err = %error,
                                "fail"
                            );
                        }),
                )
                .layer(axum::middleware::from_fn(version_ext))
                .layer(PropagateRequestIdLayer::new(X_REQUEST_ID))
                .layer(SetResponseHeaderLayer::if_not_present(
                    header::SERVER,
                    HeaderValue::from_static(SERVER),
                ))
                .layer(SetResponseHeaderLayer::if_not_present(
                    X_CONTENT_TYPE_OPTIONS,
                    HeaderValue::from_static("nosniff"),
                ))
                .layer(SetResponseHeaderLayer::if_not_present(
                    CROSS_ORIGIN_RESOURCE_POLICY,
                    HeaderValue::from_static("same-origin"),
                ))
                .layer(SetResponseHeaderLayer::if_not_present(
                    CROSS_ORIGIN_OPENER_POLICY,
                    move |res: &Response<_>| {
                        if let Some(content_type) = res.headers().get(CONTENT_TYPE)
                            && matches!(
                                content_type.as_bytes(),
                                b"text/html" | b"text/html; charset=utf-8"
                            )
                        {
                            return Some(same_origin.clone());
                        }

                        None
                    },
                ))
                .layer(SetResponseHeaderLayer::if_not_present(
                    CROSS_ORIGIN_EMBEDDER_POLICY,
                    move |res: &Response<_>| {
                        if let Some(content_type) = res.headers().get(CONTENT_TYPE)
                            && matches!(
                                content_type.as_bytes(),
                                b"text/html" | b"text/html; charset=utf-8"
                            )
                        {
                            return Some(require_corp.clone());
                        }

                        None
                    },
                ))
                .layer(SetResponseHeaderLayer::overriding(
                    header::ETAG,
                    modify_etag_for_encoding,
                ))
                .layer(axum::middleware::from_fn(metrics_middleware))
                .option_layer(via_domain.map(|via_domain| {
                    ServiceBuilder::new()
                        .layer(axum::middleware::from_fn(
                            move |mut req: axum::http::Request<_>, next: Next| {
                                let req_version = get_http_version_str(req.version());
                                req.extensions_mut().insert(ViaHeader(format!(
                                    "{req_version} {via_domain} (ordinaryd)",
                                )));

                                next.run(req)
                            },
                        ))
                        .layer(axum::middleware::from_fn(propagate_via))
                })),
        )
}

#[expect(clippy::similar_names)]
pub async fn http_cache_middleware(
    last_modified: UtcDateTime,
    last_modified_header: HeaderValue,
    req_headers: HeaderMap,
    request: Request,
    next: Next,
) -> Response {
    let response = next.run(request).await;
    let (mut parts, body) = response.into_parts();

    let body_bytes = if let Some(limit) = body.size_hint().upper()
        && let Ok(limit) = usize::try_from(limit)
        && let Ok(body_bytes) = axum::body::to_bytes(body, limit).await
    {
        body_bytes
    } else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let mut res_headers = HeaderMap::new();
    res_headers.insert(LAST_MODIFIED, last_modified_header);

    let etag_string = get_etag_hash(body_bytes.as_ref(), None);
    let etag_str = etag_string.as_str();

    if let Some(if_none_match) = req_headers.get(header::IF_NONE_MATCH)
        && let Ok(if_none_match_str) = if_none_match.to_str()
        && if_none_match_str == etag_str
    {
        res_headers.insert(header::ETAG, if_none_match.to_owned());

        return (StatusCode::NOT_MODIFIED, res_headers).into_response();
    } else if let Ok(etag_header) = HeaderValue::from_str(etag_str) {
        if let Some(if_modified_since) = req_headers.get(header::IF_MODIFIED_SINCE)
            && let Ok(if_modified_since_str) = if_modified_since.to_str()
            && let Ok(if_modified_since) = UtcDateTime::parse(if_modified_since_str, &GMT_FORMAT)
            && if_modified_since >= last_modified
        {
            res_headers.insert(header::ETAG, etag_header);
            return (StatusCode::NOT_MODIFIED, res_headers).into_response();
        }

        parts.headers.insert(header::ETAG, etag_header);
    }

    (parts, body_bytes).into_response()
}

static FOLDHASH: OnceLock<foldhash::fast::FixedState> = OnceLock::new();

#[must_use]
pub fn get_etag_hash(content: &[u8], http_cache: Option<&HttpCache>) -> String {
    if let Some(http_cache) = http_cache
        && let Some(etag_config) = &http_cache.etag
        && let Some(etag_alg) = &etag_config.alg
    {
        return match etag_alg {
            HttpEtagAlgorithm::Foldhash => {
                let hasher = FOLDHASH.get_or_init(foldhash::fast::FixedState::default);
                let result = hasher.hash_one(content);
                b64.encode(result.to_be_bytes())
            }
            HttpEtagAlgorithm::AHash => {
                let mut hasher = AHasher::default();
                hasher.write(content);
                b64.encode(hasher.finish().to_be_bytes())
            }
            HttpEtagAlgorithm::XXH3(variation) => match variation {
                XXH3Variation::Bit64 => {
                    b64.encode(xxhash_rust::xxh3::xxh3_64(content).to_be_bytes())
                }
                XXH3Variation::Bit128 => {
                    b64.encode(xxhash_rust::xxh3::xxh3_128(content).to_be_bytes())
                }
            },
            HttpEtagAlgorithm::Rustc => {
                let mut hasher = rustc_hash::FxHasher::default();
                hasher.write(content);

                b64.encode(hasher.finish().to_be_bytes())
            }
            HttpEtagAlgorithm::Blake3 => b64.encode(&blake3::hash(content).as_bytes()[0..16]),
        };
    }

    // default
    let hasher = FOLDHASH.get_or_init(foldhash::fast::FixedState::default);
    let result = hasher.hash_one(content);
    b64.encode(result.to_be_bytes())
}

#[must_use]
pub async fn propagate_via(request: Request, next: Next) -> Response {
    let via_ext = request
        .extensions()
        .get::<ViaHeader>()
        .map(ToOwned::to_owned);

    let mut response = next.run(request).await;

    if let Some(is_proxy) = response.extensions().get::<IsProxy>()
        && is_proxy.0
    {
        return response;
    }

    if let Some(via_ext) = via_ext
        && let Ok(header_value) = HeaderValue::from_str(&via_ext.0)
    {
        response.headers_mut().insert(header::VIA, header_value);
    }

    response
}

pub fn modify_etag_for_encoding(res: &Response) -> Option<HeaderValue> {
    let headers = res.headers();

    if let Some(is_proxy) = res.extensions().get::<IsProxy>()
        && is_proxy.0
    {
        return headers.get(header::ETAG).map(ToOwned::to_owned);
    }

    if let Some(curr_etag) = headers.get(header::ETAG)
        && let Ok(curr_etag_str) = curr_etag.to_str()
    {
        let etag_len = curr_etag_str.len();

        if (etag_len == 22 || etag_len == 11)
            && let Some(compression) = headers.get(header::CONTENT_ENCODING)
            && let Ok(compression_str) = compression.to_str()
        {
            let mut etag_string = curr_etag_str.to_owned();

            match compression_str {
                "gzip" => etag_string.push('1'),
                "zstd" => etag_string.push('2'),
                "br" => etag_string.push('3'),
                "deflate" => etag_string.push('4'),
                _ => (),
            }

            match HeaderValue::from_str(etag_string.as_str()) {
                Ok(v) => return Some(v),
                Err(err) => {
                    tracing::error!(%err, file = %file!(), line = %line!());
                }
            }
        } else {
            return Some(curr_etag.to_owned());
        }
    }

    None
}

pub fn check_if_none_match<'a>(headers: &'a HeaderMap, etag: &'a str) -> Option<&'a str> {
    if let Some(if_none_match) = headers.get(header::IF_NONE_MATCH)
        && let Ok(if_none_match_str) = if_none_match.to_str()
    {
        if if_none_match_str.len() < 11 {
            return None;
        }

        if (etag.len() == 23
            || etag.len() == 12
            || if_none_match_str.len() == 22
            || if_none_match_str.len() == 11)
            && if_none_match_str == etag
        {
            return Some(etag);
        }

        if &if_none_match_str[..if_none_match_str.len() - 1] == etag {
            Some(if_none_match_str)
        } else {
            None
        }
    } else {
        None
    }
}
