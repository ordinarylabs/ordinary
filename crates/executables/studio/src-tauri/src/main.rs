// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{
    fs::{File, create_dir_all},
    io::Write,
    path::Path,
};

use godfather::AdminServer;
use tauri::async_runtime::TokioRuntime;

use tracing::Metadata;
use tracing_subscriber::{fmt::format::FmtSpan, util::SubscriberInitExt};
use tracing_subscriber::{fmt::writer::MakeWriterExt, layer::SubscriberExt};

fn main() {
    let logs_dir = Path::new("./.ordinary/")
        .join("environments")
        .join("studio")
        .join("logs");

    let appender =
        tracing_appender::rolling::daily(logs_dir, "admin").with_filter(|meta: &Metadata<'_>| {
            let target = meta.target();

            target.starts_with("skyhook")
                || target.starts_with("godfather::server")
                || target.starts_with("stewball")
                || target.starts_with("startmeup")
                || target.starts_with("stencilr")
                || target.starts_with("cbwaw")
                || target.starts_with("certifiably")
                || target.starts_with("gobetween")
                || target.starts_with("tower_http")
                || target.starts_with("axum::rejection")
        });

    let json_log = tracing_subscriber::fmt::layer()
        .json()
        .with_writer(appender)
        .with_target(false)
        .with_span_events(FmtSpan::CLOSE);

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                format!(
                    "stewball=debug,cbwaw=debug,certifiably=debug,krystalship=debug,godfather=debug,stencilr=debug,skyhook=debug,startmeup=debug,tower_http=debug,axum::rejection=trace",
                )
                .into()
            }),
        )
        .with(json_log)
        .with(tracing_subscriber::fmt::layer().with_target(false).with_span_events(FmtSpan::CLOSE))
        .init();

    match rustls::crypto::aws_lc_rs::default_provider().install_default() {
        Ok(_) => {}
        Err(_self) => {
            tracing::error!("failed to install default crypto provider for rustls");
        }
    }

    std::thread::spawn(|| {
        match AdminServer::init("studio", "8080", "password", "./.ordinary") {
            Ok((_, secret)) => {
                if create_dir_all("./.ordinary/studio").is_ok() {
                    if let Ok(mut file) = File::create("./.ordinary/studio/mfa_secret") {
                        if let Err(err) = file.write_all(&secret) {
                            tracing::error!("{err}");
                        }
                    }
                };
            }
            Err(err) => tracing::error!("{err}"),
        };

        if let Ok(admin) = AdminServer::new("studio", "./ordinary") {
            if let Ok(rt) = TokioRuntime::new() {
                rt.block_on(async move {
                    if let Err(err) = admin
                        .start::<&str>(
                            godfather::SecurityMode::Insecure,
                            false,
                            false,
                            false,
                            true,
                            "localhost".to_string(),
                            vec![],
                            None,
                        )
                        .await
                    {
                        tracing::error!("{err}");
                    }
                });
            }
        }
    });

    let span = tracing::info_span!("studio");

    span.in_scope(|| krystalship_lib::run())
}
