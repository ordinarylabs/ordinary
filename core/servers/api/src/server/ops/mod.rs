// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::server::OrdinaryApiServerState;
use axum::body::Body;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use futures_util::stream::iter;
use ordinary_monitor::QueryFormat;
use serde::Deserialize;
use std::sync::Arc;
use utoipa::IntoParams;

pub mod accounts;
pub mod actions;
pub mod app;
pub mod assets;
pub mod content;
pub mod keys;
pub mod models;
pub mod root;
pub mod secrets;
pub mod templates;

#[derive(Deserialize, IntoParams)]
pub struct LogParams {
    /// project domain
    d: String,
    /// log query [reference](https://quickwit.io/docs/reference/query-language)
    q: String,
    /// query format. options: "all" | "top" | "count"
    f: String,
    /// limit (if `top` format selected)
    l: Option<usize>,
}

fn search_logs(state: &Arc<OrdinaryApiServerState>, query: &LogParams) -> Response {
    if let Some(log_manager) = &*state.log_manager {
        match query.f.as_str() {
            "all" => {
                match log_manager.search_all(&query.d, &query.q, &QueryFormat::All, &query.l) {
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
            "top" => {
                match log_manager.search_top(&query.d, &query.q, &QueryFormat::Top, &query.l) {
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
            "count" => {
                match log_manager.search_count(&query.d, &query.q, &QueryFormat::Count, &query.l) {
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
            _ => {
                tracing::error!("invalid format");
                StatusCode::BAD_REQUEST.into_response()
            }
        }
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}
