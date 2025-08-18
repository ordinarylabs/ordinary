use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use hyper::HeaderMap;
use std::sync::Arc;

#[axum::debug_handler]
pub async fn get(
    State(state): State<Arc<crate::server::ServerState>>,
    Path((domain, query)): Path<(String, String)>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("logs", domain, query);

    span.in_scope(|| {
        tracing::info!("getting logs");

        // todo: validate claims
        let _claims = match crate::server::check_ordinary_auth(&state, &headers) {
            Ok(claims) => claims,
            Err(code) => return (code, [("content-type", "plain/text")], String::new()),
        };

        match state.log_manager.search(domain, query) {
            Ok(json) => (StatusCode::OK, [("content-type", "application/json")], json),
            Err(err) => {
                tracing::error!(%err);

                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    [("content-type", "plain/text")],
                    String::new(),
                )
            }
        }
    })
}
