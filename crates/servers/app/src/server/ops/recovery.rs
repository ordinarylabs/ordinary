// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use ordinary_server_utils::Fail;

pub async fn reset_codes_start(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("auth", flv = %"wasm");

    span.in_scope(|| {
        Ok((
            StatusCode::OK,
            state.auth.reset_recovery_codes_start(&body)?,
        ))
    })
}

pub async fn reset_codes_finish(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("auth", flv = %"wasm");

    span.in_scope(|| {
        Ok((
            StatusCode::OK,
            state.auth.reset_recovery_codes_finish(&body)?,
        ))
    })
}
