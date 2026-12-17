// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;

use crate::server::openapi::APP;
use ordinary_server_utils::Fail;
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
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("app", %domain);
    let span = span.in_scope(|| tracing::info_span!("fn", nm = %name));
    let span = span.in_scope(|| tracing::info_span!("upload"));

    async {
        crate::server::auth::check(&state, &headers, 5, &domain)?;

        tracing::info!("uploading");

        let app = state.servers.get_app(&domain).await?;
        let name = app.inner.set_function(&name, &body[..]).await?;

        tracing::info!(name, "uploaded");

        Ok(StatusCode::OK.into_response())
    }
    .instrument(span)
    .await
}
