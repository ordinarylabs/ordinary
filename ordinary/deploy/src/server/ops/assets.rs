use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;

use base64::{Engine, engine::general_purpose::STANDARD as b64};

use std::sync::Arc;

#[axum::debug_handler]
pub async fn write(
    State(state): State<Arc<crate::server::ServerState>>,
    Path(mut path): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    if let Some(access_token) = headers.get("authorization") {
        if let Ok(access_token) = b64.decode(access_token) {
            println!("{:?}", access_token);
        }
    }

    if let Some(domain) = path.split("/").next() {
        println!("{domain}");
        let apps = state.apps.lock();

        if let Some((_, app)) = apps.get(domain) {
            let path = path.split_off(domain.len() + 1);
            println!("{path}");
            if let Err(err) = app.put_asset(&path, &body) {
                println!("{err}");
            }
        }
    }

    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}
