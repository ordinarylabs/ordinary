use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;

use std::sync::Arc;

#[axum::debug_handler]
pub async fn get(
    State(_state): State<Arc<crate::server::ServerState>>,
    _body: Bytes,
) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn put(
    State(_state): State<Arc<crate::server::ServerState>>,
    _body: Bytes,
) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}
