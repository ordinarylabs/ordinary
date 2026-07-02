// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::json::JsonValuable;
use async_compression::tokio::write::ZlibDecoder;
use axum::Router;
use axum::http::StatusCode;
use axum::routing::post;
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use tokio::io::AsyncWriteExt;

#[derive(Serialize, Deserialize, Debug)]
pub struct ClientEvent {
    /// timestamp
    pub ts: String,
    /// timezone
    pub tz: String,
    /// log level
    #[serde(skip_serializing)]
    pub lvl: String,
    /// version
    pub v: String,
    /// correlation id
    pub cid: String,
    /// memory id
    pub mid: String,
    /// path
    pub p: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    /// query
    pub q: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    /// fragment
    pub f: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    /// flags
    pub flg: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    /// fields
    pub fld: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing)]
    /// message
    pub msg: String,
}

#[must_use]
#[allow(clippy::ref_option)]
pub fn setup_routes<S>(client_events: &Option<bool>) -> Option<Router<S>>
where
    S: Clone + Send + Sync + 'static,
{
    if client_events == &Some(true) {
        let router = Router::new().route(
            "/.ordinary/v1/events",
            post(|body: Bytes| async move {
                let mut decoder = ZlibDecoder::new(Vec::new());
                if let Err(err) = decoder.write_all(body.as_ref()).await {
                    tracing::error!(%err);
                    return StatusCode::INTERNAL_SERVER_ERROR;
                }
                if let Err(err) = decoder.shutdown().await {
                    tracing::error!(%err);
                    return StatusCode::INTERNAL_SERVER_ERROR;
                }

                let mut events_slice = decoder.into_inner();

                let events: Vec<ClientEvent> = match simd_json::from_slice(&mut events_slice) {
                    Ok(parsed) => parsed,
                    Err(err) => {
                        tracing::error!(%err);
                        return StatusCode::INTERNAL_SERVER_ERROR;
                    }
                };

                let client_span = tracing::info_span!("client");

                client_span.in_scope(|| {
                    for mut event in events {
                        #[cfg(tracing_unstable)]
                        {
                            let level = event.lvl.as_str();
                            let message = event.msg.as_str();

                            if let Some(q) = event.q.as_mut()
                                && let Value::String(q_string) = q
                                && let Ok(q_parsed) = serde_html_form::from_str::<Value>(q_string)
                            {
                                tracing::warn!(?q_parsed);
                                *q = q_parsed;
                            }

                            if let Ok(value) = serde_json::to_value(&event) {
                                let event = JsonValuable(value);

                                match level {
                                    "TRACE" => tracing::trace!(
                                        evt = tracing::field::valuable(&event),
                                        "{message}"
                                    ),
                                    "DEBUG" => tracing::debug!(
                                        evt = tracing::field::valuable(&event),
                                        "{message}"
                                    ),
                                    "INFO" => {
                                        tracing::info!(
                                            evt = tracing::field::valuable(&event),
                                            "{message}"
                                        );
                                    }
                                    "WARN" => {
                                        tracing::warn!(
                                            evt = tracing::field::valuable(&event),
                                            "{message}"
                                        );
                                    }
                                    _ => tracing::error!(
                                        evt = tracing::field::valuable(&event),
                                        "{message}"
                                    ),
                                }
                            }
                        }

                        #[cfg(not(tracing_unstable))]
                        {
                            match event.lvl.as_ref() {
                                "TRACE" => tracing::trace!(evt = debug(&event)),
                                "DEBUG" => tracing::debug!(evt = debug(&event)),
                                "INFO" => tracing::info!(evt = debug(&event)),
                                "WARN" => tracing::warn!(evt = debug(&event)),
                                _ => tracing::error!(evt = debug(&event)),
                            }
                        }
                    }
                });

                StatusCode::OK
            }),
        );
        return Some(router);
    }

    None
}
