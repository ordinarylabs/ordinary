use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;

#[axum::debug_handler]
pub async fn invoke(State(state): State<Arc<crate::AppState>>, body: Bytes) -> impl IntoResponse {
    if let Some(idx) = body.get(0) {
        if let Some(action) = state.actions.get(*idx as usize) {
            if let Ok(res) = action.invoke(
                if body.len() > 1 {
                    Bytes::copy_from_slice(&body[1..])
                } else {
                    Bytes::new()
                },
                &state.actions,
            ) {
                return (StatusCode::OK, res);
            }
        }
    }
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn form(State(state): State<Arc<crate::AppState>>, body: Bytes) -> impl IntoResponse {
    // todo: check origin for valid template.actions routes

    if let Some(idx) = body.get(0) {
        if let Some(action) = state.actions.get(*idx as usize) {
            if let Ok(res) = action.invoke(
                if body.len() > 1 {
                    Bytes::copy_from_slice(&body[1..])
                } else {
                    Bytes::new()
                },
                &state.actions,
            ) {
                return (StatusCode::OK, res);
            }
        }
    }
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn rest(State(state): State<Arc<crate::AppState>>, body: Bytes) -> impl IntoResponse {
    if let Some(idx) = body.get(0) {
        if let Some(action) = state.actions.get(*idx as usize) {
            if let Ok(res) = action.invoke(
                if body.len() > 1 {
                    Bytes::copy_from_slice(&body[1..])
                } else {
                    Bytes::new()
                },
                &state.actions,
            ) {
                return (StatusCode::OK, res);
            }
        }
    }
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}
