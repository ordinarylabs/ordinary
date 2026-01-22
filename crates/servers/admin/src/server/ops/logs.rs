use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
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
    State(state): State<Arc<crate::server::ServerState>>,
    query: Query<Params>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let format = query.format.clone();
    let limit = query.limit;
    let query = query.query.clone();

    let span = tracing::info_span!("root");
    let span = span.in_scope(|| tracing::info_span!("root_logs"));

    span.in_scope(move || {
        match crate::server::check_ordinary_auth(&state, &headers, 1, "root") {
            Ok(account) => account,
            Err(code) => return (code, [("content-type", "plain/text")], String::new()),
        };

        let monitor_span = tracing::info_span!("monitor");

        monitor_span.in_scope(
            || match state.log_manager.search("root", &query, &format, limit) {
                Ok(json) => (StatusCode::OK, [("content-type", "application/json")], json),
                Err(err) => {
                    tracing::error!(%err);

                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        [("content-type", "plain/text")],
                        String::new(),
                    )
                }
            },
        )
    })
}

pub async fn app(
    State(state): State<Arc<crate::server::ServerState>>,
    query: Query<Params>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("app", domain = query.domain.as_str());
    let span = span.in_scope(|| tracing::info_span!("logs"));

    span.in_scope(move || {
        match crate::server::check_ordinary_auth(&state, &headers, 1, query.domain.as_str()) {
            Ok(account) => account,
            Err(code) => return (code, [("content-type", "plain/text")], String::new()),
        };

        let monitor_span = tracing::info_span!("monitor");

        monitor_span.in_scope(|| {
            match state
                .log_manager
                .search(&query.domain, &query.query, &query.format, query.limit)
            {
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
    })
}
