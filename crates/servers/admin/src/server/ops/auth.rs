use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;

use std::sync::Arc;

#[axum::debug_handler]
pub async fn login_start(
    State(state): State<Arc<super::super::ServerState>>,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("auth");

    span.in_scope(|| match state.auth.login_start(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            tracing::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    })
}

#[axum::debug_handler]
pub async fn login_finish(
    State(state): State<Arc<super::super::ServerState>>,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("auth");

    span.in_scope(|| match state.auth.login_finish(body, true) {
        Ok((v, _, _)) => (StatusCode::OK, v),
        Err(e) => {
            tracing::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    })
}

#[axum::debug_handler]
pub async fn access_get(
    State(state): State<Arc<super::super::ServerState>>,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("auth");

    span.in_scope(|| match state.auth.access_get(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            tracing::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    })
}

#[axum::debug_handler]
pub async fn logout(
    State(_state): State<Arc<super::super::ServerState>>,
    _body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("auth");

    span.in_scope(|| {
        // todo: add refresh token to block set
        (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
    })
}
