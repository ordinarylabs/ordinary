#![cfg_attr(docsrs, feature(doc_cfg))]
#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::missing_errors_doc, clippy::cast_precision_loss)]

// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

pub mod compression;
pub mod dns;
pub mod events;
pub mod headers;
pub mod json;
pub mod middleware;
pub mod reports;
pub mod response;
mod server;
pub mod tcp;
pub mod wasm;

pub use server::*;

use time::format_description::BorrowedFormatItem;
use time::macros::format_description;
use tokio::signal;

#[cfg(target_os = "linux")]
pub static SERVER: &str = concat!("ordinaryd/", env!("CARGO_PKG_VERSION"), " (Linux)");
#[cfg(target_os = "macos")]
pub static SERVER: &str = concat!("ordinaryd/", env!("CARGO_PKG_VERSION"), " (macOS)");
#[cfg(all(unix, not(target_os = "macos"), not(target_os = "linux")))]
pub static SERVER: &str = concat!("ordinaryd/", env!("CARGO_PKG_VERSION"), " (Unix)");

#[cfg(all(not(unix), not(target_os = "macos"), not(target_os = "linux")))]
pub static SERVER: &str = concat!("ordinaryd/", env!("CARGO_PKG_VERSION"));

pub static GMT_FORMAT: &[BorrowedFormatItem<'static>] = format_description!(
    "[weekday repr:short], [day] [month repr:short] [year] [hour]:[minute]:[second] GMT"
);

#[allow(clippy::missing_panics_doc)]
pub async fn shutdown_signal() {
    let ctrl_c = async {
        signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        signal::unix::signal(signal::unix::SignalKind::terminate())
            .expect("failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}
