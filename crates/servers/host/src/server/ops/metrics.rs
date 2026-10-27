// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::OrdinaryHostServerState;
use axum::extract::State;
use axum::response::IntoResponse;
use ordinary_auth::oidc::reqwest::StatusCode;
use std::sync::Arc;

pub async fn metrics(State(state): State<Arc<OrdinaryHostServerState>>) -> impl IntoResponse {
    (StatusCode::OK, state.metrics.render()).into_response()
}
