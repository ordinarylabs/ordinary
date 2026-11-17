// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::OrdinaryHostServerState;
use crate::server::openapi::ROOT;
use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use hyper::{HeaderMap, StatusCode};
use ordinary_config::{HOST_CONFIG_FILENAME, OrdinaryHostConfig};
use std::sync::Arc;
use tracing::Instrument;

#[utoipa::path(
    put,
    path = "/deploy",
    tag = ROOT,
    request_body(content = OrdinaryHostConfig, content_type = "application/json"),
    responses(
        (status = 500, description = "internal error"),
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "deploy host configuration success"),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn deploy(
    State(state): State<Arc<OrdinaryHostServerState>>,
    headers: HeaderMap,
    Json(config): Json<OrdinaryHostConfig>,
) -> impl IntoResponse {
    let span = tracing::info_span!("host");
    let span = span.in_scope(|| tracing::info_span!("deploy"));

    async {
        match crate::server::auth::check(&state, &headers, 0, "root") {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        if let Err(err) = async {
            tokio::fs::write(
                &state.host_dir.join(HOST_CONFIG_FILENAME),
                serde_json::to_string_pretty(&config)?,
            )
            .await?;

            anyhow::Ok(())
        }
        .await
        {
            tracing::error!(%err, file = %file!(), line = %line!());
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }

        let mut lock = state.config.write().await;
        *lock = config;

        StatusCode::OK.into_response()
    }
    .instrument(span)
    .await
}
