use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use stewball::bytes::BytesMut;

use std::sync::Arc;

use crate::server::WrappedApp;

#[axum::debug_handler]
pub async fn upload(
    State(state): State<Arc<crate::server::ServerState>>,
    Path((domain, idx)): Path<(String, u8)>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("upload", domain, idx);

    span.in_scope(|| {
        tracing::info!("uploading");

        let mut tmp = BytesMut::new();
        let _domain = match crate::server::check_ordinary_auth(&state, &headers, &mut tmp, 4) {
            Ok(domain) => domain,
            Err(code) => return (code, Bytes::new()),
        };

        let apps = state.apps.read();

        if let Some(WrappedApp { app, .. }) = apps.get(&domain) {
            match app.set_template(idx, &body[..]) {
                Ok(name) => {
                    tracing::info!(name, "template uploaded");
                    return (StatusCode::OK, Bytes::new());
                }
                Err(err) => {
                    tracing::error!(%err, "failed to set template");
                }
            }
        }

        (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
    })
}
