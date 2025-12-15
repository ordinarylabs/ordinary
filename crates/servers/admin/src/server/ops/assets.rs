use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;

use std::sync::Arc;

use crate::server::WrappedApp;

pub async fn write(
    State(state): State<Arc<crate::server::ServerState>>,
    Path((domain, path)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("write", domain, path);

    span.in_scope(|| {
        let account = match crate::server::check_ordinary_auth(&state, &headers, 2, &domain) {
            Ok(account) => account,
            Err(code) => return (code, Bytes::new()),
        };

        tracing::info!(account, "writing");

        let apps = state.apps.read();

        if let Some(WrappedApp { app, .. }) = apps.get(&domain) {
            if let Err(err) = app.put_asset(&path, &body) {
                tracing::error!(%err, "failed to write asset");
            } else {
                tracing::info!("written to assets");
                return (StatusCode::OK, Bytes::new());
            }
        }

        (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
    })
}
