use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::Serialize;

#[derive(Serialize)]
pub struct Jwk {}

#[derive(Serialize)]
pub struct Jwks {
    keys: Vec<Jwk>,
}

#[axum::debug_handler]
pub async fn jwks(State(state): State<Arc<crate::AppState>>) -> impl IntoResponse {
    (StatusCode::OK, Json(Jwks { keys: vec![] }))
}
