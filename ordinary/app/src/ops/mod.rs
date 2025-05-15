use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;

use crate::{ActionOp, ActionRes};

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
            println!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn invoke(State(state): State<Arc<crate::AppState>>, body: Bytes) -> impl IntoResponse {
    let idx = body[0];

    let (tx, rx) = oneshot::channel();

    if let Err(err) = state.actions_tx.send((
        ActionOp::Call(idx, bytes::Bytes::copy_from_slice(&body[1..])),
        tx,
    )) {
        println!("{err}");
        return (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new());
    }

    match rx.await {
        Ok(v) => {
            if let ActionRes::Call(v) = v {
                (StatusCode::OK, v)
            } else {
                (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
            }
        }
        Err(err) => {
            println!("{err}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}
