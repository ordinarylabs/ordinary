// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

#[cfg(tracing_unstable)]
use crate::json::JsonValuable;
use axum::Router;
use axum::http::StatusCode;
use axum::routing::post;
use bytes::BytesMut;

pub fn setup_routes<S>(path: &str) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route(
            &format!("{path}/csp"),
            post(|mut body: BytesMut| async move {
                if let Ok(report) = simd_json::from_slice::<serde_json::Value>(body.as_mut()) {
                    let csp_span = tracing::info_span!("csp");

                    csp_span.in_scope(|| {
                        #[cfg(tracing_unstable)]
                        tracing::error!(report = tracing::field::valuable(&JsonValuable(report)));

                        #[cfg(not(tracing_unstable))]
                        tracing::error!(report = tracing::field::debug(&report));
                    });

                    StatusCode::OK
                } else {
                    tracing::error!(file = %file!(), line = %line!(), "failed to parse report");
                    StatusCode::UNSUPPORTED_MEDIA_TYPE
                }
            }),
        )
        .route(
            &format!("{path}/coep"),
            post(|mut body: BytesMut| async move {
                if let Ok(report) = simd_json::from_slice::<serde_json::Value>(body.as_mut()) {
                    let coep_span = tracing::info_span!("coep");

                    coep_span.in_scope(|| {
                        #[cfg(tracing_unstable)]
                        tracing::error!(report = tracing::field::valuable(&JsonValuable(report)));

                        #[cfg(not(tracing_unstable))]
                        tracing::error!(report = tracing::field::debug(&report));
                    });

                    StatusCode::OK
                } else {
                    tracing::error!(file = %file!(), line = %line!(), "failed to parse report");
                    StatusCode::UNSUPPORTED_MEDIA_TYPE
                }
            }),
        )
}
