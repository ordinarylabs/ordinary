use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use hyper::HeaderMap;
use serde::Deserialize;

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::sync::Arc;

// !! all of this is currently done in the silliest way imaginable;
// !! will come up with a better option at some point.

#[derive(Deserialize)]
struct LogLineReqSpan {
    domain: Option<String>,
}

#[derive(Deserialize)]
struct LogLine {
    timestamp: String,
    spans: Vec<LogLineReqSpan>,
}

#[axum::debug_handler]
pub async fn get(
    State(state): State<Arc<crate::server::ServerState>>,
    Path((domain, from, to)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("get_logs", domain, from, to);

    span.in_scope(|| {
        tracing::info!("getting logs");

        // todo: validate claims
        let _claims = match crate::server::check_ordinary_auth(&state, &headers) {
            Ok(claims) => claims,
            Err(code) => return (code, String::new()),
        };

        let log_dir = std::path::Path::new("./.ordinary/environments")
            .join(&state.env_name)
            .join("logs");

        let mut out_lines = vec![];

        if let Ok(log_files) = std::fs::read_dir(log_dir) {
            for file_path in log_files {
                if let Ok(file_path) = file_path {
                    if let Ok(log_file) = File::open(file_path.path()) {
                        let reader = BufReader::new(log_file);

                        for line in reader.lines() {
                            if let Ok(line) = line {
                                if let Ok(log) = serde_json::from_str::<LogLine>(&line) {
                                    for span in log.spans {
                                        if span.domain == Some(domain.clone()) {
                                            if log.timestamp < to && log.timestamp > from {
                                                out_lines.push(line);
                                            }
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        tracing::info!(count = out_lines.len(), "lines retrieved");
        (StatusCode::OK, format!("[{}]", out_lines.join(",")))
    })
}
