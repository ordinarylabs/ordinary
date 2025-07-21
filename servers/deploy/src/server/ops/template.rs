use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;

use base64::{Engine, engine::general_purpose::STANDARD as b64};

use std::sync::Arc;

#[axum::debug_handler]
pub async fn upload(
    State(state): State<Arc<crate::server::ServerState>>,
    Path((domain, path)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    if let Some(access_token) = headers.get("authorization") {
        if let Ok(access_token) = b64.decode(access_token) {
            if let Err(err) = state.auth.verify_access_token(&access_token) {
                tracing::error!("{err}");
                return (StatusCode::UNAUTHORIZED, Bytes::new());
            }
        }
    }

    if let Ok(idx) = path.parse::<u8>() {
        let apps = state.apps.lock();

        if let Some((_, _, app)) = apps.get(&domain) {
            if let Err(err) = app.set_template(idx, &body[..]) {
                tracing::error!("{err}");
            } else {
                tracing::info!(idx, "installed");
                return (StatusCode::OK, Bytes::new());
            }
        }
    }

    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}
