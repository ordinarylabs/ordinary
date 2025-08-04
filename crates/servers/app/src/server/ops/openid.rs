use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use base64::{Engine, engine::general_purpose::STANDARD as b64};
use serde::Serialize;

// todo: https://docs.rs/openidconnect/latest/openidconnect/#openid-connect-provider-server-interface

#[axum::debug_handler]
pub async fn configuration(
    State(_state): State<Arc<crate::server::AppState>>,
) -> impl IntoResponse {
    (StatusCode::OK, ())
}

#[derive(Serialize)]
pub struct Jwk {
    kty: &'static str,
    alg: &'static str,
    crv: &'static str,
    kid: String,
    x: String,
}

#[derive(Serialize)]
pub struct Jwks {
    keys: Vec<Jwk>,
}

#[axum::debug_handler]
pub async fn jwks(State(state): State<Arc<crate::server::AppState>>) -> impl IntoResponse {
    (
        StatusCode::OK,
        Json(Jwks {
            keys: vec![Jwk {
                kty: "OKP",
                alg: "EdDSA",
                crv: "Ed25519",
                kid: "TODO: key rotation".into(),
                x: b64.encode(state.auth.token_verifying_key),
            }],
        }),
    )
}

#[axum::debug_handler]
pub async fn oauth_authorization(
    State(_state): State<Arc<crate::server::AppState>>,
) -> impl IntoResponse {
    (StatusCode::OK, ())
}
