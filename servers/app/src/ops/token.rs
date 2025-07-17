use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;

#[axum::debug_handler]
pub async fn access_get(
    State(state): State<Arc<crate::AppState>>,
    body: Bytes,
) -> impl IntoResponse {
    match state.auth.access_get(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            tracing::warn!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}
