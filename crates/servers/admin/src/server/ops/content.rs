use crate::server::WrappedApp;
use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use ordinary_types::ContentObject;
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
pub struct Params {
    domain: String,
}

pub async fn update(
    State(state): State<Arc<crate::server::ServerState>>,
    Query(query): Query<Params>,
    headers: HeaderMap,
    body: String,
) -> impl IntoResponse {
    let span = tracing::info_span!("app", domain = &query.domain);
    let span = span.in_scope(|| tracing::info_span!("content"));
    let span = span.in_scope(|| tracing::info_span!("update"));

    span.in_scope(|| {
        let account = match crate::server::check_ordinary_auth(&state, &headers, 3, &query.domain) {
            Ok(account) => account,
            Err(code) => return (code, Bytes::new()),
        };

        tracing::info!(account, "updating");

        match serde_json::from_str::<Vec<ContentObject>>(&body) {
            Ok(objects) => {
                let apps = state.apps.read();

                if let Some(WrappedApp { app, .. }) = apps.get(&query.domain) {
                    if let Err(err) = app.update_content(&objects) {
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
