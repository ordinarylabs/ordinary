// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::server::ops::{LogParams, search_logs};
use crate::server::{OrdinaryApiServerState, ROOT};
use axum::extract::{Query, State};
use axum::response::IntoResponse;
use hyper::HeaderMap;
use ordinary_monitor::LogLine;
use std::sync::Arc;

#[utoipa::path(
    get,
    path = "/logs",
    tag = ROOT,
    params(LogParams),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "logs for the host server (jsonl)", body = [LogLine]),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn logs(
    State(state): State<Arc<OrdinaryApiServerState>>,
    Query(query): Query<LogParams>,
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

        monitor_span.in_scope(|| search_logs(&state, &query))
    })
}
