use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{MatchedPath, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::{Form, Json};
use serde_json::json;

#[axum::debug_handler]
pub async fn invoke(State(state): State<Arc<crate::AppState>>, body: Bytes) -> impl IntoResponse {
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
pub async fn form(
    State(state): State<Arc<crate::AppState>>,
    path: MatchedPath,
    body: Form<serde_json::Value>,
) -> impl IntoResponse {
    // todo: check origin for valid template.actions routes

    println!("{:?}", body);

    if let Some(idx) = state.action_route_map.get(path.as_str()) {
        if let Some(action) = state.actions.get(*idx) {
            // todo: translate body into action arguments
            // action.invoke(args, &state.actions)
        }
    }

    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn rest(
    State(state): State<Arc<crate::AppState>>,
    path: MatchedPath,
    body: Json<serde_json::Value>,
) -> impl IntoResponse {
    println!("hits?");
    // todo: check origin for valid template.actions routes

    println!("{:?}", body);

    if let Some(idx) = state.action_route_map.get(path.as_str()) {
        if let Some(action) = state.actions.get(*idx) {
            // todo: translate body into action arguments
            // action.invoke(args, &state.actions)
        }
    }

    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({"sup": "hi"}).to_string()),
    )
}
