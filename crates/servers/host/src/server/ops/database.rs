// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::openapi::APP;
use crate::server::{OrdinaryHostServerState, Server};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use bytes::Bytes;
use serde::Deserialize;
use std::str::FromStr;
use std::sync::Arc;
use tracing::Instrument;
use utoipa::IntoParams;
use uuid::Uuid;

#[derive(Deserialize, IntoParams)]
pub struct PutParams {
    /// project domain
    #[serde(alias = "d")]
    domain: String,
    /// index of model in ordinary.json
    #[serde(alias = "i")]
    idx: u8,
    /// uuid of record that needs to be updated
    id: Option<String>,
}

#[utoipa::path(
    put,
    path = "/app/database/models/items",
    tag = APP,
    params(PutParams),
    request_body(content = [u8], content_type = "application/octet-stream"),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "item UUID bytes", body = [u8]),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn item_put(
    State(state): State<Arc<OrdinaryHostServerState>>,
    Query(PutParams {
        domain: d,
        idx: i,
        id,
    }): Query<PutParams>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let domain = d;
    let idx = i;

    let span = tracing::info_span!("app", %domain);
    let span = span.in_scope(|| tracing::info_span!("items", i = idx));
    let span = span.in_scope(|| tracing::info_span!("put"));

    async {
        if let Err(code) = crate::server::auth::check(&state, &headers, 0, &domain) {
            return code.into_response();
        }

        let servers = state.servers.0.read().await;

        if let Some(server) = servers.get(&0).and_then(|map| map.get(&domain))
            && let Server::App(wrapped_app) = server
        {
            match wrapped_app
                .app
                .put_item(idx, &body, id.and_then(|id| Uuid::from_str(&id).ok()))
            {
                Ok(uuid) => return (StatusCode::OK, uuid).into_response(),
                Err(err) => tracing::error!(%err, "failed to put item"),
            }
        }

        StatusCode::NOT_FOUND.into_response()
    }
    .instrument(span)
    .await
}

#[derive(Deserialize, IntoParams)]
pub struct ListParams {
    /// project domain
    #[serde(alias = "d")]
    domain: String,
    /// index of model in ordinary.json
    #[serde(alias = "i")]
    idx: u8,
}

#[utoipa::path(
    get,
    path = "/app/database/models/items",
    tag = APP,
    params(ListParams),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "items list as flexbuffer bytes", body = [u8]),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn items_list(
    State(state): State<Arc<OrdinaryHostServerState>>,
    Query(ListParams { domain: d, idx: i }): Query<ListParams>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let domain = d;
    let idx = i;

    let span = tracing::info_span!("app", %domain);
    let span = span.in_scope(|| tracing::info_span!("items", i = idx));
    let span = span.in_scope(|| tracing::info_span!("list"));

    async {
        if let Err(code) = crate::server::auth::check(&state, &headers, 1, &domain) {
            return code.into_response();
        }

        let servers = state.servers.0.read().await;

        if let Some(server) = servers.get(&0).and_then(|map| map.get(&domain))
            && let Server::App(wrapped_app) = server
        {
            match wrapped_app.app.list_items(idx, None) {
                Ok(items) => return (StatusCode::OK, items).into_response(),
                Err(err) => tracing::error!(%err, "failed to list items"),
            }
        }

        StatusCode::NOT_FOUND.into_response()
    }
    .instrument(span)
    .await
}
