// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::Server;
use crate::server::openapi::{APP, ROOT};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use serde::Deserialize;
use std::sync::Arc;
use tracing::Instrument;
use utoipa::IntoParams;

#[utoipa::path(
    get,
    path = "/keys/dh/public",
    tag = ROOT,
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "retrieved diffie-hellman public key", body = [u8]),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn host_dh_public_key(
    State(state): State<Arc<crate::server::OrdinaryHostServerState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("host");
    let span = span.in_scope(|| tracing::info_span!("keys"));
    let span = span.in_scope(|| tracing::info_span!("dh"));
    let span = span.in_scope(|| tracing::info_span!("public"));

    async {
        match crate::server::auth::check(&state, &headers, 0, "root") {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        tracing::info!("getting");

        (StatusCode::OK, state.dh_keypair.1.to_bytes()).into_response()
    }
    .instrument(span)
    .await
}

#[derive(Deserialize, IntoParams)]
pub struct PublicKeyParams {
    /// project domain
    #[serde(alias = "d")]
    domain: String,
}

#[utoipa::path(
    get,
    path = "/app/keys/dh/public",
    tag = APP,
    params(PublicKeyParams),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "retrieved diffie-hellman public key", body = [u8]),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn app_dh_public_key(
    State(state): State<Arc<crate::server::OrdinaryHostServerState>>,
    Query(PublicKeyParams { domain }): Query<PublicKeyParams>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("app", %domain);
    let span = span.in_scope(|| tracing::info_span!("keys"));
    let span = span.in_scope(|| tracing::info_span!("dh"));
    let span = span.in_scope(|| tracing::info_span!("public"));

    async {
        let account = match crate::server::auth::check(&state, &headers, 0, &domain) {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        tracing::info!(account, "getting");

        let servers = state.servers.0.read().await;

        if let Some(server) = servers.get(&0).and_then(|map| map.get(&domain))
            && let Server::App(wrapped_app) = server
        {
            return (StatusCode::OK, wrapped_app.dh_keypair.1.to_bytes()).into_response();
        }

        StatusCode::NOT_FOUND.into_response()
    }
    .instrument(span)
    .await
}
