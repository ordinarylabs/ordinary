// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{
    fs::{create_dir_all, File},
    io::Write,
};

use godfather::Admin;
use tauri::async_runtime::TokioRuntime;

use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

fn main() {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                format!(
                    "krystalship=debug,hammertime=debug,godfather=debug,skyhook=debug,startmeup=debug,tower_http=debug,axum::rejection=trace",
                )
                .into()
            }),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    std::thread::spawn(|| {
        match Admin::init("studio", "8080", "password") {
            Ok((_, secret)) => {
                if create_dir_all("./.ordinary/studio").is_ok() {
                    if let Ok(mut file) = File::create("./.ordinary/studio/mfa_secret") {
                        if let Err(err) = file.write_all(&secret) {
                            println!("{err}");
                        }
                    }
                };
            }
            Err(err) => println!("{err}"),
        };

        if let Ok(admin) = Admin::new("studio") {
            if let Ok(rt) = TokioRuntime::new() {
                rt.block_on(async move {
                    if let Err(err) = admin.start().await {
                        println!("{err}");
                    }
                });
            }
        }
    });

    krystalship_lib::run()
}
