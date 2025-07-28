use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;

use notatype::ContentObject;

use std::sync::Arc;

#[axum::debug_handler]
pub async fn update(
    State(state): State<Arc<crate::server::ServerState>>,
    Path(domain): Path<String>,
    headers: HeaderMap,
    body: String,
) -> impl IntoResponse {
    // todo: validate claims
    let _claims = match crate::server::check_ordinary_auth(&state, &headers) {
        Ok(claims) => claims,
        Err(code) => return (code, Bytes::new()),
    };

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
