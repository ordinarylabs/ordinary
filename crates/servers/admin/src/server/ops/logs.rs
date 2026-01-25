use crate::server::ServerState;
use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use futures_util::stream::iter;
use hyper::HeaderMap;
use ordinary_monitor::QueryFormat;
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
pub struct Params {
    domain: String,
    query: String,
    format: QueryFormat,
    limit: Option<usize>,
}

pub async fn root(
    State(state): State<Arc<ServerState>>,
    query: Query<Params>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("root");
    let span = span.in_scope(|| tracing::info_span!("root_logs"));

    span.in_scope(move || {
        match crate::server::check_ordinary_auth(&state, &headers, 1, "root") {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        let monitor_span = tracing::info_span!("monitor");

        monitor_span.in_scope(|| search(&state, &query))
    })
}

pub async fn app(
    State(state): State<Arc<ServerState>>,
    query: Query<Params>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("app", domain = query.domain.as_str());
    let span = span.in_scope(|| tracing::info_span!("logs"));

    span.in_scope(move || {
        match crate::server::check_ordinary_auth(&state, &headers, 1, query.domain.as_str()) {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        let monitor_span = tracing::info_span!("monitor");

        monitor_span.in_scope(|| search(&state, &query))
    })
}

fn search(state: &Arc<ServerState>, query: &Query<Params>) -> Response {
    match query.format {
        QueryFormat::All => {
            match state.log_manager.search_all(
                &query.domain,
                &query.query,
                &query.format,
                &query.limit,
            ) {
                Ok(json) => (
                    StatusCode::OK,
                    [("content-type", "application/jsonl")],
                    Body::from_stream(iter(json)),
                )
                    .into_response(),
                Err(err) => {
                    tracing::error!(%err);
                    StatusCode::INTERNAL_SERVER_ERROR.into_response()
                }
            }
        }
        QueryFormat::Top => {
            match state.log_manager.search_top(
                &query.domain,
                &query.query,
                &query.format,
                &query.limit,
            ) {
                Ok(json) => (
                    StatusCode::OK,
                    [("content-type", "application/jsonl")],
                    Body::from_stream(iter(json)),
                )
                    .into_response(),
                Err(err) => {
                    tracing::error!(%err);
                    StatusCode::INTERNAL_SERVER_ERROR.into_response()
                }
            }
        }
        QueryFormat::Count => {
            match state.log_manager.search_count(
                &query.domain,
                &query.query,
                &query.format,
                &query.limit,
            ) {
                Ok(count) => (
                    StatusCode::OK,
                    [("content-type", "text/plain")],
                    count.to_string(),
                )
                    .into_response(),
                Err(err) => {
                    tracing::error!(%err);
                    StatusCode::INTERNAL_SERVER_ERROR.into_response()
                }
            }
        }
    }
}
