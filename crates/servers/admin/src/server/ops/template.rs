use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;

use std::sync::Arc;

#[axum::debug_handler]
pub async fn upload(
    State(state): State<Arc<crate::server::ServerState>>,
    Path((domain, path)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    // todo: validate claims
    let _claims = match crate::server::check_ordinary_auth(&state, &headers) {
        Ok(claims) => claims,
        Err(code) => return (code, Bytes::new()),
    };

    if let Ok(idx) = path.parse::<u8>() {
        let apps = state.apps.lock();

        if let Some((_, app, _)) = apps.get(&domain) {
            match app.set_template(idx, &body[..]) {
                Ok(name) => {
                    tracing::info!("template ({}) '{}' installed", idx, name);
                    return (StatusCode::OK, Bytes::new());
                }
                Err(err) => {
                    tracing::error!("{err}");
                }
            }
        }
    }

    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}
