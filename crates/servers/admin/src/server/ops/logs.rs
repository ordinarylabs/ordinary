use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use hyper::HeaderMap;
use insightful::QueryFormat;
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
pub struct Params {
    query: String,
    format: QueryFormat,
    limit: Option<usize>,
}

pub async fn root(
    State(state): State<Arc<crate::server::ServerState>>,
    query: Query<Params>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let format = query.format.clone();
    let limit = query.limit;
    let query = query.query.to_owned();

    let span = tracing::info_span!("root_logs");

    span.in_scope(move || {
        let account = match crate::server::check_ordinary_auth(&state, &headers, 1, "root") {
            Ok(account) => account,
            Err(code) => return (code, [("content-type", "plain/text")], String::new()),
        };

        tracing::info!(account, "retrieving");

        match state.log_manager.search("all".into(), query, format, limit) {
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

pub async fn admin(
    State(state): State<Arc<crate::server::ServerState>>,
    Path(domain): Path<String>,
    query: Query<Params>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let format = query.format.clone();
    let limit = query.limit;
    let query = query.query.to_owned();

    let span = tracing::info_span!("admin_logs", domain);

    span.in_scope(move || {
        let account = match crate::server::check_ordinary_auth(&state, &headers, 1, &domain) {
            Ok(account) => account,
            Err(code) => return (code, [("content-type", "plain/text")], String::new()),
        };

        tracing::info!(account, "retrieving");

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

pub async fn app(
    State(state): State<Arc<crate::server::ServerState>>,
    Path(domain): Path<String>,
    query: Query<Params>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let format = query.format.clone();
    let limit = query.limit;
    let query = query.query.to_owned();

    let span = tracing::info_span!("app_logs", domain);

    span.in_scope(move || {
        let account = match crate::server::check_ordinary_auth(&state, &headers, 1, &domain) {
            Ok(account) => account,
            Err(code) => return (code, [("content-type", "plain/text")], String::new()),
        };

        tracing::info!(account, "retrieving");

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
