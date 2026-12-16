// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::openapi::APP;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum_extra::extract::Query;
use serde::Deserialize;
use std::sync::Arc;
use tracing::Instrument;
use utoipa::IntoParams;

#[derive(Deserialize, IntoParams)]
pub struct WriteParams {
    /// project domain
    #[serde(alias = "d")]
    domain: String,
    /// relative path of asset from `assets_dir`
    #[serde(alias = "p")]
    path: String,
}

#[utoipa::path(
    put,
    path = "/app/assets",
    tag = APP,
    request_body(content = [u8], content_type = "application/octet-stream"),
    params(WriteParams),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "write an asset for an application"),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn write(
    State(state): State<Arc<crate::server::OrdinaryHostServerState>>,
    Query(WriteParams { domain, path }): Query<WriteParams>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("app", %domain);
    let span = span.in_scope(|| tracing::info_span!("assets", %path));
    let span = span.in_scope(|| tracing::info_span!("write"));

    async {
        match crate::server::auth::check(&state, &headers, 2, &domain) {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        tracing::info!("writing");

        let _servers = state.servers.0.read().await;

        if let Some(wrapped_app) = state.servers.get_app_opt(&domain).await {
            if let Err(err) = wrapped_app.inner.put_asset(&path, &body).await {
                tracing::error!(%err, file = %file!(), line = %line!(), "failed");
            } else {
                tracing::info!("written");
                return StatusCode::OK.into_response();
            }
        }

        StatusCode::INTERNAL_SERVER_ERROR.into_response()
    }
    .instrument(span)
    .await
}

#[derive(Deserialize, IntoParams)]
pub struct DeleteParams {
    /// project domain
    #[serde(alias = "d")]
    domain: String,
    /// list of asset files to skip deleting
    #[serde(default, alias = "s")]
    skip: Vec<String>,
}

#[utoipa::path(
    delete,
    path = "/app/assets",
    tag = APP,
    params(DeleteParams),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "write an asset for an application"),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn delete(
    State(state): State<Arc<crate::server::OrdinaryHostServerState>>,
    Query(DeleteParams {
        domain,
        skip: skip_list,
    }): Query<DeleteParams>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("app", %domain);
    #[cfg(tracing_unstable)]
    let span = span
        .in_scope(|| tracing::info_span!("assets", skip = tracing::field::valuable(&skip_list)));
    #[cfg(not(tracing_unstable))]
    let span =
        span.in_scope(|| tracing::info_span!("assets", skip = tracing::field::debug(&skip_list)));
    let span = span.in_scope(|| tracing::info_span!("delete"));

    async {
        match crate::server::auth::check(&state, &headers, 2, &domain) {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        tracing::info!("writing");

        let _servers = state.servers.0.read().await;

        if let Some(wrapped_app) = state.servers.get_app_opt(&domain).await {
            if let Err(err) = wrapped_app.inner.delete_assets(&skip_list) {
                tracing::error!(%err, file = %file!(), line = %line!(), "failed");
            } else {
                tracing::info!("written");
                return StatusCode::OK.into_response();
            }
        }

        StatusCode::INTERNAL_SERVER_ERROR.into_response()
    }
    .instrument(span)
    .await
}
