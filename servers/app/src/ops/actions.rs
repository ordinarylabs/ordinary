use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{MatchedPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::{Form, Json};
use notatype::Kind;
use serde_json::json;

use base64::{Engine as B64Engine, engine::general_purpose::STANDARD as b64};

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

    // todo: check cookies for access/refresh tokens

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
    headers: HeaderMap,
    body: Json<serde_json::Value>,
) -> impl IntoResponse {
    // todo: check origin for valid template.actions routes

    if let Some(val) = headers.get("authorization") {
        if let Ok(str_val) = val.to_str() {
            if let Some(b64_token) = str_val.strip_prefix("Ordinary ") {
                if let Ok(token) = b64.decode(b64_token) {
                    match state.auth.verify_access_token(&token) {
                        Ok(real_claims) => {
                            if let Ok(claims_root) = flexbuffers::Reader::get_root(real_claims) {
                                for claim in claims_root.as_vector().iter() {
                                    println!(
                                        "uuid: {:?}",
                                        claim
                                            .as_vector()
                                            .iter()
                                            .map(|v| v.as_u8())
                                            .collect::<Vec<u8>>()
                                    )
                                }
                            }
                        }
                        Err(err) => println!("{err}"),
                    }
                }
            }
        }
    };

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
