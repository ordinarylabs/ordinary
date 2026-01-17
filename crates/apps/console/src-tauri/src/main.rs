// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::missing_errors_doc)]

use ordinaryd::{Cli, LogFileRotation, LogLevel, ProvisionMode};

fn main() {
    let ordinaryd_args = Cli {
        init: true,
        password: "password".into(),
        mfa_stored: true,
        data_dir: "./.ordinary".into(),
        environment: "console".into(),
        port: Some(8080),
        redirect_port: None,
        storage_size: Some(10_000_000),
        log_headers: true,
        json_logs: true,
        insecure: true,
        insecure_cookies: true,
        log_level: LogLevel::Debug,
        log_index: true,
        log_index_interval_min: 15,
        log_index_interval_max: 45,
        log_max_ttl_days: 7,
        log_clean_interval_min: 30,
        log_clean_interval_max: 90,
        log_size: true,
        stdio_logs: true,
        stdio_pretty: false,
        admin_domain: Some("console.ordinary.local".into()),
        admin_contacts: None,
        dedicated_ports: true,
        domain_override: None,
        with_span_timing: true,
        user: "root".into(),
        project_dir: None,
        provision: ProvisionMode::Localhost,
        stdio_json: false,
        log_file_rotation: LogFileRotation::Day,
        log_ips: false,
    };

    if let Ok(logs_dir) = ordinaryd::setup(&ordinaryd_args) {
        std::thread::spawn(move || {
            let Ok(rt) = tokio::runtime::Runtime::new() else {
                tracing::error!("failed to start runtime");
                return;
            };

            rt.block_on(async {
                if let Err(err) = ordinaryd::run(&ordinaryd_args, &logs_dir.into_boxed_path()).await
                {
                    tracing::error!(%err, "ordinaryd");
                }
            });
        });
    }

    let span = tracing::info_span!("console");
    span.in_scope(krystalship_lib::run);
}
