// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;

use crate::server::Server;
use crate::server::openapi::APP;
use serde::Deserialize;
use std::sync::Arc;
use tracing::Instrument;
use utoipa::IntoParams;

#[derive(Deserialize, IntoParams)]
pub struct Params {
    /// project domain
    #[serde(alias = "d")]
    domain: String,
    /// function name in the ordinary.json
    #[serde(alias = "n", alias = "nm")]
    name: String,
}

#[utoipa::path(
    put,
    path = "/app/functions",
    tag = APP,
    request_body(content = [u8], content_type = "application/octet-stream"),
    params(Params),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "upload a function to an application"),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn upload(
    State(state): State<Arc<crate::server::OrdinaryHostServerState>>,
    Query(Params { domain, name }): Query<Params>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("app", %domain);
    let span = span.in_scope(|| tracing::info_span!("fn", nm = %name));
    let span = span.in_scope(|| tracing::info_span!("upload"));

    async {
        match crate::server::auth::check(&state, &headers, 5, &domain) {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        tracing::info!("uploading");

        let servers = state.servers.0.read().await;

        if let Some(server) = servers.get(&0).and_then(|map| map.get(&domain))
            && let Server::App(wrapped_app) = server
        {
            match wrapped_app.app.set_function(&name, &body[..]).await {
                Ok(name) => {
                    tracing::info!(name, "uploaded");
                    return StatusCode::OK.into_response();
                }
                Err(err) => {
                    tracing::error!(%err, "failed");
                }
            }
        }

        StatusCode::INTERNAL_SERVER_ERROR.into_response()
    }
    .instrument(span)
    .await
}
