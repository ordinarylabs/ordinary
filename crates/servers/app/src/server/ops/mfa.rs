// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use ordinary_server_utils::Fail;

pub async fn reset_totp_start(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("auth", flv = %"wasm");

    span.in_scope(|| Ok((StatusCode::OK, state.auth.reset_totp_mfa_start(&body)?)))
}

pub async fn reset_totp_finish(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("auth", flv = %"wasm");

    span.in_scope(|| Ok((StatusCode::OK, state.auth.reset_totp_mfa_finish(&body)?)))
}

pub async fn lost_totp_start(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("auth", flv = %"wasm");

    span.in_scope(|| Ok((StatusCode::OK, state.auth.lost_totp_mfa_start(body)?)))
}

pub async fn lost_totp_finish(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("auth", flv = %"wasm");

    span.in_scope(|| Ok((StatusCode::OK, state.auth.lost_totp_mfa_finish(body)?)))
}
