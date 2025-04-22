use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;

use std::sync::Arc;

#[axum::debug_handler]
pub async fn list(State(state): State<Arc<crate::AdminState>>, body: Bytes) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn create(State(state): State<Arc<crate::AdminState>>, body: Bytes) -> impl IntoResponse {
    match state.auth.group_create(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn assign(State(state): State<Arc<crate::AdminState>>, body: Bytes) -> impl IntoResponse {
    match state.auth.group_assign(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}
