// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::ProvisionMode;
use ordinary_config::{
    OrdinaryHostConfig, RedactedHashAlg, STANDARD_HTTP_PORT, STANDARD_HTTPS_PORT,
};
use ordinary_host::server::OrdinaryHostServer;
use ordinary_monitor::tracing::logger::OrdinaryLogger;
use ordinary_server_utils::{SecurityMode, shutdown_signal};
use std::net::Ipv6Addr;
use std::path::Path;
use tokio::net::TcpListener;

#[allow(
    clippy::fn_params_excessive_bools,
    clippy::too_many_arguments,
    clippy::similar_names
)]
pub async fn run(
    project_dir: impl AsRef<Path>,
    data_dir: &str,
    storage_size: usize,
    log_sizes: bool,
    insecure: bool,
    insecure_cookies: bool,
    log_headers: bool,
    log_ips: bool,
    https_port: Option<u16>,
    http_port: Option<u16>,
    provision: &ProvisionMode,
    stored_logs: bool,
    logger: Option<OrdinaryLogger>,
    redacted_hash: Option<RedactedHashAlg>,
    dedicated_ports: bool,
    openapi: bool,
    swagger: bool,
    danger_dns_no_verify: bool,
) -> anyhow::Result<()> {
    tracing::debug!("starting host...");

    tracing::debug!("reading config...");
    let config = OrdinaryHostConfig::get(project_dir, true)?;
    config.validate()?;

    let host_dir = Path::new(&data_dir).join("hosts").join(&config.domain);

    fs_err::create_dir_all(&host_dir)?;

    let server_span = tracing::info_span!("server", pid = std::process::id());

    tracing::debug!("constructing host server...");
    let host_server =
        OrdinaryHostServer::new(config.clone(), &data_dir, storage_size, logger, log_sizes).await?;

    let cert_dir_path = host_dir.join("certs");

    tracing::debug!("initializing listeners...");

    let insecure_redirect_listener = if insecure {
        None
    } else {
        let insecure_redirect_port =
            http_port.unwrap_or(config.http_port.unwrap_or(STANDARD_HTTP_PORT));

        Some(TcpListener::bind((Ipv6Addr::UNSPECIFIED, insecure_redirect_port)).await?)
    };

    let primary_http_port = if insecure {
        http_port.unwrap_or(config.http_port.unwrap_or(STANDARD_HTTP_PORT))
    } else {
        https_port.unwrap_or(config.https_port.unwrap_or(STANDARD_HTTPS_PORT))
    };

    let primary_http_listener =
        TcpListener::bind((Ipv6Addr::UNSPECIFIED, primary_http_port)).await?;

    let redacted_hash = match redacted_hash.unwrap_or_default() {
        RedactedHashAlg::None => None,
        RedactedHashAlg::Blake2 => Some(RedactedHashAlg::Blake2),
        RedactedHashAlg::Blake3 => Some(RedactedHashAlg::Blake3),
    };

    tracing::debug!("starting host server...");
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
            primary_http_listener,
            !insecure_cookies,
            log_headers,
            log_ips,
            log_sizes,
            insecure_redirect_listener,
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
