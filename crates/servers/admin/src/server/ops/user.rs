use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use hyper::HeaderMap;

use std::sync::Arc;

#[axum::debug_handler]
pub async fn list(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    _body: Bytes,
) -> impl IntoResponse {
    // todo: validate that this token can list users
    let _claims = match crate::server::check_ordinary_auth(&state, &headers) {
        Ok(claims) => claims,
        Err(code) => return (code, Bytes::new()),
    };

    (StatusCode::OK, Bytes::new())
}

#[axum::debug_handler]
pub async fn create(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    _body: Bytes,
) -> impl IntoResponse {
    // todo: validate that this token can create users
    let _claims = match crate::server::check_ordinary_auth(&state, &headers) {
        Ok(claims) => claims,
        Err(code) => return (code, Bytes::new()),
    };

    (StatusCode::OK, Bytes::new())
}

#[axum::debug_handler]
pub async fn delete(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    _body: Bytes,
) -> impl IntoResponse {
    // todo: validate that this token can delete users
    let _claims = match crate::server::check_ordinary_auth(&state, &headers) {
        Ok(claims) => claims,
        Err(code) => return (code, Bytes::new()),
    };

    (StatusCode::OK, Bytes::new())
}
