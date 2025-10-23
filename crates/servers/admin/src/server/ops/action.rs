use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use stewball::bytes::BytesMut;

use std::sync::Arc;

use crate::server::WrappedApp;

#[axum::debug_handler]
pub async fn install(
    State(state): State<Arc<crate::server::ServerState>>,
    Path((domain, idx)): Path<(String, u8)>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("install", domain, idx);

    span.in_scope(|| {
        tracing::info!("installing");

        let mut tmp = BytesMut::new();
        let check_domain = match crate::server::check_ordinary_auth(&state, &headers, &mut tmp, 5) {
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
            match app.set_action(idx, &body[..]) {
                Ok(name) => {
                    tracing::info!(name, "action installed");
                    return (StatusCode::OK, Bytes::new());
                }
                Err(err) => {
                    tracing::error!("{err}");
                }
            }
        }

        (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
    })
}
