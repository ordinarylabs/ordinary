// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::server::{ADMIN, OrdinaryApiServerState, ROOT};
use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use futures_util::stream::iter;
use hyper::HeaderMap;
use ordinary_monitor::{LogLine, QueryFormat};
use serde::Deserialize;
use std::sync::Arc;
use utoipa::IntoParams;

#[derive(Deserialize, IntoParams)]
pub struct Params {
    /// project domain
    d: String,
    /// log query [reference](https://quickwit.io/docs/reference/query-language)
    q: String,
    /// query format. options: "all" | "top" | "count"
    f: String,
    /// limit (if `top` format selected)
    l: Option<usize>,
}

#[utoipa::path(
    get,
    path = "/logs",
    tag = ROOT,
    params(Params),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "logs for the host server", body = [LogLine]),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn root(
    State(state): State<Arc<OrdinaryApiServerState>>,
    Query(query): Query<Params>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("root");
    let span = span.in_scope(|| tracing::info_span!("root_logs"));

    span.in_scope(move || {
        match crate::server::check_ordinary_auth(&state, &headers, 1, "root") {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        let monitor_span = tracing::info_span!("monitor");

        monitor_span.in_scope(|| search(&state, &query))
    })
}

#[utoipa::path(
    get,
    path = "/app/logs",
    tags = [ROOT, ADMIN],
    params(Params),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "logs for an application", body = [LogLine]),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn app(
    State(state): State<Arc<OrdinaryApiServerState>>,
    Query(query): Query<Params>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("app", domain = %query.d);
    let span = span.in_scope(|| tracing::info_span!("logs"));

    span.in_scope(move || {
        match crate::server::check_ordinary_auth(&state, &headers, 1, query.d.as_str()) {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        let monitor_span = tracing::info_span!("monitor");

        monitor_span.in_scope(|| search(&state, &query))
    })
}

fn search(state: &Arc<OrdinaryApiServerState>, query: &Params) -> Response {
    if let Some(log_manager) = &*state.log_manager {
        match query.f.as_str() {
            "all" => {
                match log_manager.search_all(&query.d, &query.q, &QueryFormat::All, &query.l) {
                    Ok(json) => (
                        StatusCode::OK,
                        [("content-type", "application/jsonl")],
                        Body::from_stream(iter(json)),
                    )
                        .into_response(),
                    Err(err) => {
                        tracing::error!(%err);
                        StatusCode::INTERNAL_SERVER_ERROR.into_response()
                    }
                }
            }
            "top" => {
                match log_manager.search_top(&query.d, &query.q, &QueryFormat::Top, &query.l) {
                    Ok(json) => (
                        StatusCode::OK,
                        [("content-type", "application/jsonl")],
                        Body::from_stream(iter(json)),
                    )
                        .into_response(),
                    Err(err) => {
                        tracing::error!(%err);
                        StatusCode::INTERNAL_SERVER_ERROR.into_response()
                    }
                }
            }
            "count" => {
                match log_manager.search_count(&query.d, &query.q, &QueryFormat::Count, &query.l) {
                    Ok(count) => (
                        StatusCode::OK,
                        [("content-type", "text/plain")],
                        count.to_string(),
                    )
                        .into_response(),
                    Err(err) => {
                        tracing::error!(%err);
                        StatusCode::INTERNAL_SERVER_ERROR.into_response()
                    }
                }
            }
            _ => {
                tracing::error!("invalid format");
                StatusCode::BAD_REQUEST.into_response()
            }
        }
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}
