// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use ordinary_server_utils::Fail;

pub async fn delete_start(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("auth", flv = %"wasm");

    span.in_scope(|| {
        let res = state.auth.delete_account_start(&body)?;

        Ok((StatusCode::OK, res))
    })
}

pub async fn delete_finish(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("auth", flv = %"wasm");

    span.in_scope(|| {
        state.auth.delete_account_finish(&body)?;

        Ok(StatusCode::OK)
    })
}
