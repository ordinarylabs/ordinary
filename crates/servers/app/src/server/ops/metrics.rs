// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::OrdinaryAppServerState;
use axum::extract::State;
use axum::response::IntoResponse;
use ordinary_auth::oidc::reqwest::StatusCode;
use std::sync::Arc;

pub async fn metrics(State(state): State<Arc<OrdinaryAppServerState>>) -> impl IntoResponse {
    let lock = state.metrics.read();

    if let Some(metrics) = &*lock {
        (StatusCode::OK, metrics.render()).into_response()
    } else {
        StatusCode::NOT_IMPLEMENTED.into_response()
    }
}
