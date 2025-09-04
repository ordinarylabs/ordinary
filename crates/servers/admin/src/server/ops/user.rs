use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use hyper::HeaderMap;
use stewball::bytes::BytesMut;

use std::sync::Arc;

#[axum::debug_handler]
pub async fn list(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    _body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("list_users");

    span.in_scope(|| {
        tracing::info!("listing");

        // todo: validate that this token can list users
        let mut tmp = BytesMut::new();
        let _claims = match crate::server::check_ordinary_auth(&state, &headers, &mut tmp) {
            Ok(claims) => claims,
            Err(code) => return (code, Bytes::new()),
        };

        (StatusCode::OK, Bytes::new())
    })
}

#[axum::debug_handler]
pub async fn create(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    _body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("create_user");

    span.in_scope(|| {
        tracing::info!("creating");
        // todo: validate that this token can create users
        let mut tmp = BytesMut::new();
        let _claims = match crate::server::check_ordinary_auth(&state, &headers, &mut tmp) {
            Ok(claims) => claims,
            Err(code) => return (code, Bytes::new()),
        };

        (StatusCode::OK, Bytes::new())
    })
}

#[axum::debug_handler]
pub async fn delete(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    _body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("delete_user");

    span.in_scope(|| {
        tracing::info!("deleting");

        // todo: validate that this token can delete users
        let mut tmp = BytesMut::new();
        let _claims = match crate::server::check_ordinary_auth(&state, &headers, &mut tmp) {
            Ok(claims) => claims,
            Err(code) => return (code, Bytes::new()),
        };

        (StatusCode::OK, Bytes::new())
    })
}
