// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::middleware::DomainExt;
use crate::tcp::Port;
use crate::{NODE_ID, ORDINARYD_SEMVER, get_http_version_str};
use axum::extract::{MatchedPath, Request};
use axum::middleware::Next;
use axum::response::IntoResponse;
use metrics_exporter_prometheus::{Matcher, PrometheusBuilder, PrometheusHandle};
use std::sync::Arc;
use std::time::{Duration, Instant};
use sysinfo::{MINIMUM_CPU_UPDATE_INTERVAL, System, get_current_pid};
use tokio::sync::watch::Sender;
use tracing::{Instrument, Span};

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

pub fn setup_metrics(span: &Span, signal_tx: Sender<()>) -> anyhow::Result<PrometheusHandle> {
    let pid = get_current_pid()?;
    let system = Arc::new(tokio::sync::Mutex::new(System::new_all()?));

    let handle = PrometheusBuilder::new()
        .set_buckets_for_metric(
            Matcher::Full("http_requests_duration_seconds".into()),
            HISTOGRAM_SECONDS,
        )?
        .install_recorder()?;

    let handle_clone = handle.clone();
    let span = span.clone();

    tokio::spawn(
        async move {
            {
                tokio::time::sleep(MINIMUM_CPU_UPDATE_INTERVAL).await;
                let mut sys = system.lock().await;
                sys.refresh_all();
            }

            let labels = base_labels(&[]);

            loop {
                let mut sys = system.lock().await;

                sys.refresh_all();

                if let Some(process) = sys.process(pid) {
                    let cpu_ct = sys.cpus().len() as f64;
                    let process_du = process.disk_usage();

                    metrics::gauge!("system_cpu_count", &labels).set(cpu_ct);
                    metrics::gauge!("system_cpu_usage_ratio", &labels)
                        .set(f64::from(sys.global_cpu_usage()) / cpu_ct / 100.0);

                    metrics::gauge!("system_memory_bytes", &labels).set(sys.total_memory() as f64);
                    metrics::gauge!("system_memory_usage_bytes", &labels)
                        .set(sys.used_memory() as f64);
                    metrics::gauge!("system_memory_free_bytes", &labels)
                        .set(sys.free_memory() as f64);
                    metrics::gauge!("system_memory_available_bytes", &labels)
                        .set(sys.available_memory() as f64);

                    metrics::gauge!("process_cpu_usage_ratio", &labels)
                        .set(f64::from(process.cpu_usage()) / cpu_ct / 100.0);
                    metrics::gauge!("process_cpu_time_seconds_total", &labels)
                        .set(process.accumulated_cpu_time() as f64 / 1000.0);

                    if let Some(thread_count) = num_threads::num_threads() {
                        metrics::gauge!("process_thread_count", &labels)
                            .set(usize::from(thread_count) as f64);
                    }

                    metrics::gauge!("process_memory_real_bytes", &labels)
                        .set(process.memory() as f64);
                    metrics::gauge!("process_memory_virtual_bytes", &labels)
                        .set(process.virtual_memory() as f64);

                    metrics::gauge!(
                        description: "total number of bytes read from disk",
                        "process_disk_read_bytes_total",
                        &labels,
                    )
                    .set(process_du.total_read_bytes as f64);
                    metrics::gauge!(
                        description: "total number of bytes written to disk",
                        "process_disk_write_bytes_total",
                        &labels,
                    )
                    .set(process_du.total_written_bytes as f64);
                }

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
        }
        .instrument(span),
    );

    Ok(handle)
}

#[inline]
pub fn tcp_metrics(port: u16) -> metrics::Gauge {
    let labels = base_labels(&[("port", port.to_string())]);

    metrics::counter!(
        description: "total number of TCP connections established",
        "tcp_connections_total",
        &labels,
    )
    .increment(1);

    let connections_gauge = metrics::gauge!(
        description: "current number of open TCP connections",
        "tcp_connections_open",
        &labels,
    );
    connections_gauge.increment(1.0);

    connections_gauge
}

#[inline]
pub fn ws_metrics(
    domain_string: String,
    port_string: String,
    version_string: String,
    path_string: String,
) -> metrics::Gauge {
    let labels = base_labels(&[
        ("domain", domain_string),
        ("port", port_string),
        ("version", version_string),
        ("path", path_string),
    ]);

    metrics::counter!(
        description: "total number of WebSocket connections established",
        "ws_connections_total",
        &labels,
    )
    .increment(1);

    let connections_gauge = metrics::gauge!(
        description: "current number of open WebSocket connections",
        "ws_connections_open",
        &labels,
    );
    connections_gauge.increment(1.0);

    connections_gauge
}

pub async fn metrics_middleware(req: Request, next: Next) -> impl IntoResponse {
    let start = Instant::now();

    let version_string = get_http_version_str(req.version());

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
        ("version", version_string.to_string()),
        ("method", method_string),
        ("path", path_string),
        ("status", status_string),
    ]);

    metrics::counter!(
        description: "total number of HTTP requests served",
        "http_requests_total",
        &labels,
    )
    .increment(1);

    metrics::histogram!(
        description: "distribution of request durations for HTTP requests served",
        "http_requests_duration_seconds",
        &labels,
    )
    .record(latency);

    res
}
