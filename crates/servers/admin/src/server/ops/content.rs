use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;

use notatype::ContentObject;
use stewball::bytes::BytesMut;

use std::sync::Arc;

use crate::server::WrappedApp;

#[axum::debug_handler]
pub async fn update(
    State(state): State<Arc<crate::server::ServerState>>,
    Path(domain): Path<String>,
    headers: HeaderMap,
    body: String,
) -> impl IntoResponse {
    let span = tracing::info_span!("update", domain);

    span.in_scope(|| {
        tracing::info!("updating");

        let mut tmp = BytesMut::new();

        let check_domain = match crate::server::check_ordinary_auth(&state, &headers, &mut tmp, 3) {
            Ok(domain) => domain,
            Err(code) => return (code, Bytes::new()),
        };

        if let Some(cd) = check_domain {
            if cd != domain {
                return (StatusCode::UNAUTHORIZED, Bytes::new());
            }
        }

        match serde_json::from_str::<Vec<ContentObject>>(&body) {
            Ok(objects) => {
                let apps = state.apps.read();

                if let Some(WrappedApp { app, .. }) = apps.get(&domain) {
                    if let Err(err) = app.update_content(objects) {
                        tracing::error!(%err, "failed to update content");
                    } else {
                        tracing::info!("content updated");
                        return (StatusCode::OK, Bytes::new());
                    }
                }
            }
            Err(err) => {
                tracing::error!(%err, "failed to deserialize");
            }
        }

        (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
    })
}
