use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;

use base64::{Engine, engine::general_purpose::STANDARD as b64};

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
pub async fn access_get_json(
    State(state): State<Arc<crate::AppState>>,
    refresh_token: String,
) -> impl IntoResponse {
    match b64.decode(refresh_token) {
        Ok(token) => match state.auth.access_get(token.into()) {
            Ok(v) => return (StatusCode::OK, b64.encode(v)),
            Err(e) => println!("{e}"),
        },
        Err(e) => println!("{e}"),
    }

    (StatusCode::INTERNAL_SERVER_ERROR, String::new())
}
