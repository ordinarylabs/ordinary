// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::OrdinaryHostServerState;
use crate::server::openapi::ROOT;
use crate::server::ops::{
    LogFilesParams, LogMetadataParams, log_files_helper, log_files_metadata_helper,
};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use hyper::HeaderMap;
use ordinary_monitor::LogLine;
use serde::Deserialize;
use std::sync::Arc;
use tracing::Instrument;
use utoipa::IntoParams;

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
    State(state): State<Arc<OrdinaryHostServerState>>,
    Query(query): Query<LogMetadataParams>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("root");
    let span = span.in_scope(|| tracing::info_span!("logs"));

    async {
        match crate::server::auth::check(&state, &headers, 1, "root") {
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
    State(state): State<Arc<OrdinaryHostServerState>>,
    Query(query): Query<LogFilesParams>,
    Path(file_name): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("root", domain = %query.domain);
    let span = span.in_scope(|| tracing::info_span!("logs"));

    async move {
        match crate::server::auth::check(&state, &headers, 1, "root") {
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

#[derive(Deserialize, IntoParams)]
pub struct LockParams {
    /// account name
    #[serde(alias = "a")]
    account: String,
}

#[utoipa::path(
    post,
    path = "/moderation/lock",
    tags = [ROOT],
    params(LockParams),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "successfully locked"),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn lock(
    State(state): State<Arc<OrdinaryHostServerState>>,
    Query(query): Query<LockParams>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("root");
    let span = span.in_scope(|| tracing::info_span!("lock"));

    span.in_scope(|| {
        match crate::server::auth::check(&state, &headers, 1, "root") {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        match state
            .account_lock_manager
            .lock_account(query.account.as_str())
        {
            Ok(()) => StatusCode::OK.into_response(),
            Err(err) => {
                tracing::error!(%err, file = %file!(), line = %line!());
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        }
    })
}

#[utoipa::path(
    post,
    path = "/moderation/unlock",
    tags = [ROOT],
    params(LockParams),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "successfully unlocked"),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn unlock(
    State(state): State<Arc<OrdinaryHostServerState>>,
    Query(query): Query<LockParams>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("root");
    let span = span.in_scope(|| tracing::info_span!("lock"));

    span.in_scope(|| {
        match crate::server::auth::check(&state, &headers, 1, "root") {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        match state
            .account_lock_manager
            .unlock_account(query.account.as_str())
        {
            Ok(()) => StatusCode::OK.into_response(),
            Err(err) => {
                tracing::error!(%err, file = %file!(), line = %line!());
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        }
    })
}
