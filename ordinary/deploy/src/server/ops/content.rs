use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;

use axum::Json;
use base64::{Engine, engine::general_purpose::STANDARD as b64};
use notatype::ContentObject;

use std::sync::Arc;

#[axum::debug_handler]
pub async fn update(
    State(state): State<Arc<crate::server::ServerState>>,
    Path(domain): Path<String>,
    headers: HeaderMap,
    body: Json<Vec<ContentObject>>,
) -> impl IntoResponse {
    if let Some(access_token) = headers.get("authorization") {
        if let Ok(access_token) = b64.decode(access_token) {
            println!("{:?}", access_token);
        }
    }

    let apps = state.apps.lock();

    if let Some((_, _, app)) = apps.get(&domain) {
        if let Err(err) = app.update_content(body.0) {
            println!("{err}");
        } else {
            return (StatusCode::OK, Bytes::new());
        }
    }

    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}
