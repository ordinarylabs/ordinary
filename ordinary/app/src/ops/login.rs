use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;

#[axum::debug_handler]
pub async fn start(State(state): State<Arc<crate::AppState>>, body: Bytes) -> impl IntoResponse {
    match state.auth.login_start(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn finish(State(state): State<Arc<crate::AppState>>, body: Bytes) -> impl IntoResponse {
    match state.auth.login_finish(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}
