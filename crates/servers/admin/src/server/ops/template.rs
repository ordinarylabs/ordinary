use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;

use crate::server::WrappedApp;
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
pub struct Params {
    domain: String,
    idx: u8,
}
pub async fn upload(
    State(state): State<Arc<crate::server::ServerState>>,
    Query(Params { domain, idx }): Query<Params>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("app", domain);
    let span = span.in_scope(|| tracing::info_span!("template", idx));
    let span = span.in_scope(|| tracing::info_span!("upload"));

    span.in_scope(|| {
        let account = match crate::server::check_ordinary_auth(&state, &headers, 4, &domain) {
            Ok(account) => account,
            Err(code) => return (code, Bytes::new()),
        };

        tracing::info!(account, "uploading");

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
