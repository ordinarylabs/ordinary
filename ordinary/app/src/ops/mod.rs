use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;

pub mod assets;
pub mod login;
pub mod registration;
pub mod templates;

#[axum::debug_handler]
pub async fn access_get(
    State(state): State<Arc<crate::AppState>>,
    body: Bytes,
) -> impl IntoResponse {
    match state.auth.access_get(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn invoke(State(state): State<Arc<crate::AppState>>, body: Bytes) -> impl IntoResponse {
    let idx = body[0];

    let (tx, rx) = oneshot::channel();

    if let Err(err) = state
        .extensions_tx
        .send((idx, bytes::Bytes::copy_from_slice(&body[1..]), tx))
    {
        log::error!("{err}");
        return (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new());
    }

    match rx.await {
        Ok(v) => (StatusCode::OK, v),
        Err(err) => {
            log::error!("{err}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}
