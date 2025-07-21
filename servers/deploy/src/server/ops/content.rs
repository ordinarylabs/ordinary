use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;

use base64::{Engine, engine::general_purpose::STANDARD as b64};
use notatype::ContentObject;

use std::sync::Arc;

#[axum::debug_handler]
pub async fn update(
    State(state): State<Arc<crate::server::ServerState>>,
    Path(domain): Path<String>,
    headers: HeaderMap,
    body: String,
) -> impl IntoResponse {
    if let Some(access_token) = headers.get("authorization") {
        if let Ok(access_token) = b64.decode(access_token) {
            if let Err(err) = state.auth.verify_access_token(&access_token) {
                tracing::error!("{err}");
                return (StatusCode::UNAUTHORIZED, Bytes::new());
            }
        }
    }

    match serde_json::from_str::<Vec<ContentObject>>(&body) {
        Ok(objects) => {
            let apps = state.apps.lock();

            if let Some((_, app, _)) = apps.get(&domain) {
                if let Err(err) = app.update_content(objects) {
                    tracing::error!("{err}");
                } else {
                    tracing::info!("updated");
                    return (StatusCode::OK, Bytes::new());
                }
            }
        }
        Err(err) => {
            tracing::error!("{err}");
        }
    }

    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}
