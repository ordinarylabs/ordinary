use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;

use crate::server::WrappedApp;
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
pub struct Params {
    domain: String,
    path: String,
}

pub async fn write(
    State(state): State<Arc<crate::server::ServerState>>,
    Query(query): Query<Params>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("app", domain = &query.domain);
    let span = span.in_scope(|| tracing::info_span!("assets", path = &query.path));
    let span = span.in_scope(|| tracing::info_span!("write"));

    span.in_scope(|| {
        match crate::server::check_ordinary_auth(&state, &headers, 2, &query.domain) {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        tracing::info!("writing");

        let apps = state.apps.read();

        if let Some(WrappedApp { app, .. }) = apps.get(&query.domain) {
            if let Err(err) = app.put_asset(&query.path, &body) {
                tracing::error!(%err, "failed");
            } else {
                tracing::info!("written");
                return StatusCode::OK.into_response();
            }
        }

        StatusCode::INTERNAL_SERVER_ERROR.into_response()
    })
}
