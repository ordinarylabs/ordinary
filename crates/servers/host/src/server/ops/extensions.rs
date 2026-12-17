// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::OrdinaryHostServerState;
use crate::server::openapi::APP;
use crate::server::openapi::{HOST, ROOT};
use axum::extract::State;
use axum::extract::{Path, Query};
use axum::http::HeaderMap;
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use bytes::Bytes;
use ordinary_config::HostExtensionConfig;
use ordinary_server_utils::Fail;
use ordinary_storage::ArtifactKind;
use serde::Deserialize;
use std::sync::Arc;
use tracing::Instrument;
use utoipa::IntoParams;

#[utoipa::path(
    get,
    path = "/extensions",
    tag = HOST,
    responses(
        (status = 200, description = "extensions for this instance", body = [HostExtensionConfig]),
    ),
)]
pub async fn list(State(state): State<Arc<OrdinaryHostServerState>>) -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, mime::APPLICATION_JSON.as_ref())],
        state.extensions_string.clone(),
    )
}

#[derive(Deserialize, IntoParams)]
pub struct Params {
    /// extension name in the ordinaryd.json
    #[serde(alias = "n", alias = "nm")]
    name: String,
}

#[utoipa::path(
    put,
    path = "/extensions",
    tag = ROOT,
    request_body(content = [u8], content_type = "application/octet-stream"),
    params(Params),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "upload an extension for a host"),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn upload(
    State(state): State<Arc<OrdinaryHostServerState>>,
    Query(Params { name }): Query<Params>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("host");
    let span = span.in_scope(|| tracing::info_span!("ext", %name));
    let span = span.in_scope(|| tracing::info_span!("upload"));

    async {
        crate::server::auth::check(&state, &headers, 0, "root")?;

        let config = state.config.read().await;
        let Some(extension_config) = config
            .extensions
            .iter()
            .find(|e| e.name_validated() == name)
        else {
            return Err(Fail::NotFound("extension not found"));
        };

        tracing::info!("uploading");

        state
            .storage
            .artifact
            .put(
                &name,
                ArtifactKind::Extension {
                    registry: &extension_config
                        .registry
                        .clone()
                        .unwrap_or(config.domain.clone()),
                },
                body.as_ref(),
            )
            .await?;

        tracing::info!(name, "uploaded");

        Ok(StatusCode::OK.into_response())
    }
    .instrument(span)
    .await
}

#[derive(Deserialize, IntoParams)]
pub struct DomainParams {
    /// project domain
    #[serde(alias = "d")]
    domain: String,
}

#[utoipa::path(
    get,
    path = "/app/extensions",
    tag = APP,
    params(DomainParams),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "extensions for this instance", body = [HostExtensionConfig]),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn app_list(
    State(state): State<Arc<OrdinaryHostServerState>>,
    Query(query): Query<DomainParams>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("app", domain = %query.domain);
    let span = span.in_scope(|| tracing::info_span!("extensions"));

    async move {
        crate::server::auth::check(&state, &headers, 1, query.domain.as_str())?;

        tracing::info!("list");

        Ok((
            StatusCode::OK,
            [(header::CONTENT_TYPE, mime::APPLICATION_JSON.as_ref())],
            state.extensions_string.clone(), // todo: only include the extensions the app has access to
        )
            .into_response())
    }
    .instrument(span)
    .await
}

#[utoipa::path(
    get,
    path = "/app/extensions/bin/{name}",
    tag = APP,
    params(DomainParams),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "extensions for this instance", body = [u8]),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn app_bin(
    State(state): State<Arc<OrdinaryHostServerState>>,
    Path(name): Path<String>,
    Query(query): Query<DomainParams>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("app", domain = %query.domain);
    let span = span.in_scope(|| tracing::info_span!("extensions"));

    async move {
        crate::server::auth::check(&state, &headers, 1, query.domain.as_str())?;

        tracing::info!(nm = %name, "bin");

        Ok((
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/octet-stream")],
            Bytes::new(), // todo: send down the WASM bytes for the extension
        )
            .into_response())
    }
    .instrument(span)
    .await
}
