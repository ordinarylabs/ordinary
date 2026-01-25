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
        let account = match crate::server::check_ordinary_auth(&state, &headers, 2, &query.domain) {
            Ok(account) => account,
            Err(code) => return (code, Bytes::new()),
        };

        tracing::info!(account, "writing");

        let apps = state.apps.read();

        if let Some(WrappedApp { app, .. }) = apps.get(&query.domain) {
            if let Err(err) = app.put_asset(&query.path, &body) {
                tracing::error!(%err, "failed to write asset");
            } else {
                tracing::info!("written to assets");
                return (StatusCode::OK, Bytes::new());
            }
        }

        (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
    })
}
