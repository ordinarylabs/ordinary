use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use hyper::HeaderMap;
use insightful::QueryFormat;
use serde::Deserialize;
use std::sync::Arc;
use stewball::bytes::BytesMut;

#[derive(Deserialize)]
pub struct Params {
    query: String,
    format: QueryFormat,
    limit: Option<usize>,
}

#[axum::debug_handler]
pub async fn get(
    State(state): State<Arc<crate::server::ServerState>>,
    Path(domain): Path<String>,
    query: Query<Params>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let format = query.format.clone();
    let limit = query.limit;
    let query = query.query.to_owned();

    let span = tracing::info_span!("logs", domain);

    span.in_scope(move || {
        let mut tmp = BytesMut::new();
        let check_domain = match crate::server::check_ordinary_auth(&state, &headers, &mut tmp, 1) {
            Ok(domain) => domain,
            Err(code) => return (code, [("content-type", "plain/text")], String::new()),
        };

        if let Some(cd) = check_domain {
            if cd != domain {
                return (
                    StatusCode::UNAUTHORIZED,
                    [("content-type", "plain/text")],
                    String::new(),
                );
            }
        }

        match state.log_manager.search(domain, query, format, limit) {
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
