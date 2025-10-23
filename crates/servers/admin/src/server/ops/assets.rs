use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use stewball::bytes::BytesMut;

use std::sync::Arc;

use crate::server::WrappedApp;

#[axum::debug_handler]
pub async fn write(
    State(state): State<Arc<crate::server::ServerState>>,
    Path((domain, path)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("write", domain, path);

    span.in_scope(|| {
        tracing::info!("writing");

        let mut tmp = BytesMut::new();
        let check_domain = match crate::server::check_ordinary_auth(&state, &headers, &mut tmp, 2) {
            Ok(domain) => domain,
            Err(code) => return (code, Bytes::new()),
        };

        if let Some(cd) = check_domain {
            if cd != domain {
                return (StatusCode::UNAUTHORIZED, Bytes::new());
            }
        }

        let apps = state.apps.read();

        if let Some(WrappedApp { app, .. }) = apps.get(&domain) {
            if let Err(err) = app.put_asset(&path, &body) {
                tracing::error!(%err, "failed to write asset");
            } else {
                tracing::info!("written to assets");
                return (StatusCode::OK, Bytes::new());
            }
        }

        (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
    })
}
