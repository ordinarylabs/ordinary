use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;

use serde::{Deserialize, Serialize};

use std::sync::Arc;

#[axum::debug_handler]
pub async fn list(State(state): State<Arc<crate::server::ServerState>>, body: Bytes) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn create(State(state): State<Arc<crate::server::ServerState>>, body: Bytes) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn add(State(state): State<Arc<crate::server::ServerState>>, body: Bytes) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn assign(State(state): State<Arc<crate::server::ServerState>>, body: Bytes) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}
#[axum::debug_handler]
pub async fn remove(State(state): State<Arc<crate::server::ServerState>>, body: Bytes) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[derive(Deserialize, Serialize)]
pub struct UserSettings {}

#[axum::debug_handler]
pub async fn get_settings(
    State(state): State<Arc<crate::server::ServerState>>,
    body: Bytes,
) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn put_settings(
    State(state): State<Arc<crate::server::ServerState>>,
    body: Bytes,
) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}
