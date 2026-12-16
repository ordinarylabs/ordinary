// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::OrdinaryHostServerState;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum_extra::response::FileStream;
use hyper::header;
use ordinary_monitor::service::FileResult;
use serde::Deserialize;
use std::sync::Arc;
use tokio_util::io::ReaderStream;
use tracing::Instrument;
use utoipa::IntoParams;

pub mod accounts;
pub mod app;
pub mod assets;
pub mod builtins;
pub mod database;
pub mod deploy;
pub mod extensions;
pub mod functions;
pub mod keys;
pub mod metrics;
pub mod root;
pub mod secrets;

#[derive(Deserialize, IntoParams)]
pub struct LogMetadataParams {
    /// project domain
    #[serde(alias = "d")]
    domain: String,
}

pub async fn log_files_metadata_helper(
    state: &Arc<OrdinaryHostServerState>,
    query: &LogMetadataParams,
) -> impl IntoResponse {
    let monitor_span = tracing::info_span!("monitor");

    async {
        if let Some(monitor) = &*state.monitor {
            match monitor.metadata(&query.domain).await {
                Ok(lfm) => match serde_json::to_string(&lfm) {
                    Ok(json) => (
                        StatusCode::OK,
                        [(header::CONTENT_TYPE, mime::APPLICATION_JSON.as_ref())],
                        json,
                    )
                        .into_response(),
                    Err(err) => {
                        tracing::error!(%err, file = %file!(), line = %line!());
                        (StatusCode::INTERNAL_SERVER_ERROR, "failed to parse JSON").into_response()
                    }
                },
                Err(err) => {
                    tracing::error!(%err, file = %file!(), line = %line!());
                    (StatusCode::INTERNAL_SERVER_ERROR, "failed to get metadata").into_response()
                }
            }
        } else {
            (StatusCode::NOT_FOUND, "no monitor set up").into_response()
        }
    }
    .instrument(monitor_span)
    .await
}

#[derive(Deserialize, IntoParams)]
pub struct LogFilesParams {
    /// project domain
    #[serde(alias = "d")]
    domain: String,
    /// cursor (bytes)
    #[serde(alias = "c")]
    cursor: Option<usize>,
}

pub async fn log_files_helper(
    state: &Arc<OrdinaryHostServerState>,
    query: &LogFilesParams,
    file_name: &str,
) -> impl IntoResponse {
    let monitor_span = tracing::info_span!("monitor");

    async {
        if let Some(monitor) = &*state.monitor {
            match monitor
                .file(query.domain.as_str(), file_name, query.cursor)
                .await
            {
                Ok(file_res) => match file_res {
                    FileResult::File(file, compressed) => {
                        let stream = ReaderStream::new(file);
                        let file_stream_resp = FileStream::new(stream).file_name(file_name);

                        if compressed {
                            (
                                StatusCode::OK,
                                [
                                    (header::CONTENT_TYPE, "application/jsonl"),
                                    (header::CONTENT_ENCODING, "zstd"),
                                ],
                                file_stream_resp,
                            )
                                .into_response()
                        } else {
                            (
                                StatusCode::OK,
                                [(header::CONTENT_TYPE, "application/jsonl")],
                                file_stream_resp,
                            )
                                .into_response()
                        }
                    }
                    FileResult::Bytes(bytes) => (
                        StatusCode::OK,
                        [(header::CONTENT_TYPE, "application/jsonl")],
                        bytes,
                    )
                        .into_response(),
                },
                Err(err) => {
                    tracing::error!(%err, file = %file!(), line = %line!());
                    (StatusCode::INTERNAL_SERVER_ERROR, "failed to get file").into_response()
                }
            }
        } else {
            (StatusCode::NOT_FOUND, "no monitor set up").into_response()
        }
    }
    .instrument(monitor_span)
    .await
}
