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

        let mut tmp = BytesMut::new();
        let _domain = match crate::server::check_ordinary_auth(&state, &headers, &mut tmp, 1) {
            Ok(domain) => domain,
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

        let mut tmp = BytesMut::new();
        let _domain = match crate::server::check_ordinary_auth(&state, &headers, &mut tmp, 0) {
            Ok(domain) => domain,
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

        let mut tmp = BytesMut::new();
        let _domain = match crate::server::check_ordinary_auth(&state, &headers, &mut tmp, 0) {
            Ok(domain) => domain,
            Err(code) => return (code, Bytes::new()),
        };

        (StatusCode::OK, Bytes::new())
    })
}
