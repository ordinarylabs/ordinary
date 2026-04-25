// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::server::ops::{
    LogFilesParams, LogMetadataParams, log_files_helper, log_files_metadata_helper,
};
use crate::server::{OrdinaryApiServerState, ROOT};
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use hyper::HeaderMap;
use ordinary_monitor::LogLine;
use std::sync::Arc;
use tracing::Instrument;

#[utoipa::path(
    get,
    path = "/logs/metadata",
    tag = ROOT,
    params(LogMetadataParams),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "log files metadata", body = [LogLine]),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn log_files_metadata(
    State(state): State<Arc<OrdinaryApiServerState>>,
    Query(query): Query<LogMetadataParams>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("root");
    let span = span.in_scope(|| tracing::info_span!("logs"));

    async {
        match crate::server::check_ordinary_auth(&state, &headers, 1, "root") {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        log_files_metadata_helper(&state, &query)
            .await
            .into_response()
    }
    .instrument(span)
    .await
}

#[utoipa::path(
    get,
    path = "/logs/files/{file}",
    tags = [ROOT],
    params(LogFilesParams),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "jsonl log lines compressed with Zstd", body = [LogLine]),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn log_files(
    State(state): State<Arc<OrdinaryApiServerState>>,
    Query(query): Query<LogFilesParams>,
    Path(file_name): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("app", domain = %query.d);
    let span = span.in_scope(|| tracing::info_span!("logs"));

    async move {
        match crate::server::check_ordinary_auth(&state, &headers, 1, "root") {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        log_files_helper(&state, &query, file_name.as_str())
            .await
            .into_response()
    }
    .instrument(span)
    .await
}
