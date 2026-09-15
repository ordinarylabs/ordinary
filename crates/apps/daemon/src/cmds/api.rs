// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::ProvisionMode;
use ordinary_config::{RedactedHashAlg, STANDARD_HTTP_PORT, STANDARD_HTTPS_PORT};
use ordinary_host::server::OrdinaryHostServer;
use ordinary_monitor::tracing::logger::OrdinaryLogger;
use ordinary_server_utils::{SecurityMode, shutdown_signal};
use std::net::Ipv6Addr;
use std::path::Path;
use tokio::net::TcpListener;

#[allow(clippy::fn_params_excessive_bools, clippy::too_many_arguments)]
pub async fn run(
    environment: &str,
    data_dir: &str,
    storage_size: usize,
    log_sizes: bool,
    insecure: bool,
    insecure_cookies: bool,
    log_headers: bool,
    log_ips: bool,
    port: Option<u16>,
    redirect_port: Option<u16>,
    provision: &ProvisionMode,
    stored_logs: bool,
    logger: Option<OrdinaryLogger>,
    redacted_header_hash: &str,
    dedicated_ports: bool,
    openapi: bool,
    swagger: bool,
    danger_dns_no_verify: bool,
) -> anyhow::Result<()> {
    tracing::debug!("starting multi-domain...");

    let environment_path = Path::new(&data_dir).join("environments").join(environment);

    fs_err::create_dir_all(&environment_path)?;

    let server_span = tracing::info_span!("server", env = %environment, pid = std::process::id());

    tracing::debug!("constructing API server...");

    let host_server =
        OrdinaryHostServer::new(environment, &environment_path, storage_size, logger).await?;

    let cert_dir_path = environment_path.join("certs");

    let port = if insecure {
        port.unwrap_or(STANDARD_HTTP_PORT)
    } else {
        port.unwrap_or(STANDARD_HTTPS_PORT)
    };

    let listener = TcpListener::bind((Ipv6Addr::UNSPECIFIED, port)).await?;

    let redirect_listener = if insecure {
        None
    } else {
        let redirect_port = redirect_port.unwrap_or(STANDARD_HTTP_PORT);

        Some(TcpListener::bind((Ipv6Addr::UNSPECIFIED, redirect_port)).await?)
    };

    tracing::debug!("starting API server...");

    let redacted_hash = match redacted_header_hash {
        "blake2" => Some(RedactedHashAlg::Blake2),
        "blake3" => Some(RedactedHashAlg::Blake3),
        _ => None,
    };

    host_server
        .start(
            server_span,
            if insecure {
                SecurityMode::Insecure
            } else {
                SecurityMode::Secure(
                    cert_dir_path,
                    match provision {
                        ProvisionMode::Localhost => ordinary_server_utils::ProvisionMode::Localhost,
                        ProvisionMode::Staging => ordinary_server_utils::ProvisionMode::Staging,
                        ProvisionMode::Production => {
                            ordinary_server_utils::ProvisionMode::Production
                        }
                    },
                )
            },
            listener,
            !insecure_cookies,
            log_headers,
            log_ips,
            log_sizes,
            redirect_listener,
            dedicated_ports,
            stored_logs,
            redacted_hash,
            openapi,
            swagger,
            shutdown_signal,
            danger_dns_no_verify,
        )
        .await
}
