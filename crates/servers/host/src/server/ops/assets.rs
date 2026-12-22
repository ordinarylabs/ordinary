// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::openapi::APP;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum_extra::extract::Query;
use ordinary_server_utils::Fail;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tracing::Instrument;
use utoipa::{IntoParams, ToSchema};

#[derive(Deserialize, IntoParams)]
pub struct MetadataParams {
    /// project domain
    #[serde(alias = "d")]
    domain: String,
}

#[derive(Serialize, ToSchema)]
pub struct AssetMetadataResponse {
    size: u64,
    path: String,
    mime: String,
    etag: String,
    last_modified: String,
}

#[derive(Serialize, ToSchema)]
pub struct MetadataResponse {
    count: usize,
    size: u64,
    assets: Vec<AssetMetadataResponse>,
}

#[utoipa::path(
    get,
    path = "/app/assets/metadata",
    tag = APP,
    params(DeleteParams),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "read assets metadata for an application", body = MetadataResponse),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn metadata(
    State(state): State<Arc<crate::server::OrdinaryHostServerState>>,
    Query(MetadataParams { domain }): Query<MetadataParams>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("app", %domain);
    let span = span.in_scope(|| tracing::info_span!("assets"));
    let span = span.in_scope(|| tracing::info_span!("metadata"));

    async {
        crate::server::auth::check(&state, &headers, 2, &domain)?;

        tracing::info!("reading");

        let wrapped_app = state.servers.get_app(&domain).await?;
        let assets_metadata = wrapped_app.inner.assets_metadata()?;

        let metadata_response = MetadataResponse {
            count: assets_metadata.count,
            size: assets_metadata.size,
            assets: assets_metadata
                .assets
                .iter()
                .map(|asset| AssetMetadataResponse {
                    size: asset.size,
                    path: asset.path.clone(),
                    mime: asset.mime.clone(),
                    etag: asset.etag.clone(),
                    last_modified: asset.last_modified.clone(),
                })
                .collect::<Vec<_>>(),
        };

        Ok((StatusCode::OK, axum::Json(metadata_response)).into_response())
    }
    .instrument(span)
    .await
}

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
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("app", %domain);
    let span = span.in_scope(|| tracing::info_span!("assets", %path));
    let span = span.in_scope(|| tracing::info_span!("write"));

    async {
        crate::server::auth::check(&state, &headers, 2, &domain)?;

        tracing::info!("writing");

        let wrapped_app = state.servers.get_app(&domain).await?;
        wrapped_app.inner.put_asset(&path, &body).await?;

        Ok(StatusCode::OK.into_response())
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
        (status = 200, description = "delete assets for an application"),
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
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("app", %domain);
    #[cfg(tracing_unstable)]
    let span = span
        .in_scope(|| tracing::info_span!("assets", skip = tracing::field::valuable(&skip_list)));
    #[cfg(not(tracing_unstable))]
    let span =
        span.in_scope(|| tracing::info_span!("assets", skip = tracing::field::debug(&skip_list)));
    let span = span.in_scope(|| tracing::info_span!("delete"));

    async {
        crate::server::auth::check(&state, &headers, 2, &domain)?;

        tracing::info!("deleting");

        let wrapped_app = state.servers.get_app(&domain).await?;
        wrapped_app.inner.assets_delete_all(&skip_list)?;

        Ok(StatusCode::OK.into_response())
    }
    .instrument(span)
    .await
}
