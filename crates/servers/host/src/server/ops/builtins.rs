// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::OrdinaryHostServerState;
use crate::server::openapi::ADMIN;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use ordinary_config::OrdinaryHostLimits;
use std::sync::Arc;

#[utoipa::path(
    get,
    path = "/limits",
    tag = ADMIN,
    responses(
        (status = 200, description = "limits for this instance", body = OrdinaryHostLimits),
    ),
)]
pub async fn limits(State(state): State<Arc<OrdinaryHostServerState>>) -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json")],
        state.limits_string.clone(),
    )
}

#[utoipa::path(
    get,
    path = "/healthz",
    tag = ADMIN,
    responses(
        (status = 200, description = "health check endpoint for this instance"),
    ),
)]
pub async fn health() -> impl IntoResponse {
    StatusCode::OK
}
