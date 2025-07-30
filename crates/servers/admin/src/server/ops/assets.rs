use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;

use std::sync::Arc;

#[axum::debug_handler]
pub async fn write(
    State(state): State<Arc<crate::server::ServerState>>,
    Path((domain, path)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    // todo: verify claims
    let _claims = match crate::server::check_ordinary_auth(&state, &headers) {
        Ok(claims) => claims,
        Err(code) => return (code, Bytes::new()),
    };

    let apps = state.apps.lock();

    if let Some((_, app, _)) = apps.get(&domain) {
        if let Err(err) = app.put_asset(&path, &body) {
            tracing::error!("{err}");
        } else {
            tracing::info!("'{}' written to assets", path);
            return (StatusCode::OK, Bytes::new());
        }
    }

    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}
