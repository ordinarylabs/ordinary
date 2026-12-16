// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use base64::{Engine as B64Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use hyper::{HeaderMap, header};
use ordinary_server_utils::Fail;

pub async fn reset_login_start(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("auth", flv = %"wasm");

    span.in_scope(|| {
        Ok((
            StatusCode::OK,
            state.auth.reset_password_login_start(&body)?,
        ))
    })
}

pub async fn reset_login_finish(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("auth", flv = %"wasm");

    span.in_scope(|| {
        Ok((
            StatusCode::OK,
            state.auth.reset_password_login_finish(&body)?,
        ))
    })
}

pub async fn reset_registration_start(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("auth", flv = %"wasm");

    span.in_scope(|| {
        let mut token: Vec<u8> = vec![];

        if let Some(val) = headers.get(header::AUTHORIZATION)
            && let Ok(str_val) = val.to_str()
            && let Some(b64_token) = str_val.strip_prefix("Bearer ")
            && let Ok(t) = b64.decode(b64_token)
        {
            token = t;
        }

        if token.is_empty() {
            return Err(Fail::Unauthorized("invalid token"));
        }

        Ok((
            StatusCode::OK,
            state
                .auth
                .reset_password_registration_start(&body, &token)?,
        ))
    })
}

pub async fn reset_registration_finish(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("auth", flv = %"wasm");

    span.in_scope(|| {
        let mut token: Vec<u8> = vec![];

        if let Some(val) = headers.get(header::AUTHORIZATION)
            && let Ok(str_val) = val.to_str()
            && let Some(b64_token) = str_val.strip_prefix("Bearer ")
            && let Ok(t) = b64.decode(b64_token)
        {
            token = t;
        }

        if token.is_empty() {
            return Err(Fail::Unauthorized("invalid token"));
        }

        Ok((
            StatusCode::OK,
            state
                .auth
                .reset_password_registration_finish(&body, &token)?,
        ))
    })
}

pub async fn forgot_start(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("auth", flv = %"wasm");

    span.in_scope(|| Ok((StatusCode::OK, state.auth.forgot_password_start(body)?)))
}

pub async fn forgot_finish(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("auth", flv = %"wasm");

    span.in_scope(|| Ok((StatusCode::OK, state.auth.forgot_password_finish(body)?)))
}
