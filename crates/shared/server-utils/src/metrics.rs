// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::middleware::DomainExt;
use crate::tcp::Port;
use crate::{NODE_ID, ORDINARYD_SEMVER};
use axum::extract::{MatchedPath, Request};
use axum::middleware::Next;
use axum::response::IntoResponse;
use metrics_exporter_prometheus::{Matcher, PrometheusBuilder, PrometheusHandle};
use std::time::{Duration, Instant};
use tokio::sync::watch::Sender;

#[inline]
#[must_use]
pub fn base_labels(init: &[(&'static str, String)]) -> Vec<(&'static str, String)> {
    let mut out = Vec::with_capacity(init.len() + 2);

    out.push(("ordinaryd", (*ORDINARYD_SEMVER).clone()));
    out.push(("node", (*NODE_ID).clone()));

    out.extend_from_slice(init);

    out
}

const HISTOGRAM_SECONDS: &[f64] = &[
    0.000_1, 0.0025, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0,
];

pub fn setup_metrics(signal_tx: Sender<()>) -> anyhow::Result<PrometheusHandle> {
    let handle = PrometheusBuilder::new()
        .set_buckets_for_metric(
            Matcher::Full("http_requests_duration_seconds".into()),
            HISTOGRAM_SECONDS,
        )?
        .install_recorder()?;

    let handle_clone = handle.clone();

    tokio::spawn(async move {
        loop {
            tokio::select! {
                // todo: make upkeep interval configurable
                () = tokio::time::sleep(Duration::from_secs(5)) => (),
                () = signal_tx.closed() => {
                    tracing::warn!("no longer running upkeep on metrics");
                    break;
                }
            }

            handle_clone.run_upkeep();
        }
    });

    Ok(handle)
}

pub async fn metrics_middleware(req: Request, next: Next) -> impl IntoResponse {
    let start = Instant::now();

    let version_string = format!("{:?}", req.version());

    let domain_string = req
        .extensions()
        .get::<DomainExt>()
        .map_or("unknown", |de| de.0.as_str())
        .to_string();

    let port_string = req
        .extensions()
        .get::<Port>()
        .map_or(0, |port| port.0)
        .to_string();

    let method_string = req.method().as_str().to_string();

    let path_string = if let Some(matched_path) = req.extensions().get::<MatchedPath>() {
        matched_path.as_str().to_owned()
    } else {
        "unmatched".to_owned()
    };

    let res = next.run(req).await;

    let latency = start.elapsed().as_micros() as f64 / 1_000_000.0;
    let status_string = res.status().as_u16().to_string();

    let labels = base_labels(&[
        ("domain", domain_string),
        ("port", port_string),
        ("version", version_string),
        ("method", method_string),
        ("path", path_string),
        ("status", status_string),
    ]);

    metrics::counter!("http_requests_total", &labels).increment(1);
    metrics::histogram!("http_requests_duration_seconds", &labels).record(latency);

    res
}
