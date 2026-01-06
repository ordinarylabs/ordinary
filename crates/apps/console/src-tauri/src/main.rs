// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::missing_errors_doc)]

use std::process::{Command, Stdio};

use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::{fmt::format::FmtSpan, util::SubscriberInitExt};

fn main() {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                "stewball=debug,cbwaw=debug,certifiably=debug,krystalship=debug,godfather=debug,stencilr=debug,skyhook=debug,startmeup=debug,tower_http=debug,axum::rejection=trace".to_string()
                    .into()
            }),
        )
        .with(tracing_subscriber::fmt::layer().with_target(false).with_span_events(FmtSpan::CLOSE))
        .init();

    std::thread::spawn(|| {
        match Command::new("ordinaryd")
            .args([
                "--init",
                "--password",
                "password",
                "--mfa-stored",
                "--environment",
                "console",
                "--port",
                "8080",
                "--storage-size",
                "10000000",
                "--log-headers",
                "--json-logs",
                "--insecure",
                "--insecure-cookies",
                "--log-level",
                "debug",
                "--log-index",
                "--log-size",
                "--stdio-logs",
                "--admin-domain",
                "console.ordinary.local",
                "--dedicated-ports",
                "--with-span-timing",
            ])
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .output()
        {
            Ok(_) => tracing::info!("done"),
            Err(msg) => tracing::error!(%msg, "terminated"),
        }
    });

    let span = tracing::info_span!("console");

    span.in_scope(krystalship_lib::run);
}
