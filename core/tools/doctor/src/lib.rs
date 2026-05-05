#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::missing_errors_doc)]

// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use std::env::home_dir;
use std::process::{Command, Output};

const RUST_SH: &str = include_str!("../scripts/rust.sh");

#[cfg(all(target_os = "macos", any(target_arch = "aarch64", target_arch = "arm")))]
const BINARYEN_ARM64_MACOS_SH: &str = include_str!("../scripts/binaryen-arm64-macos.sh");
#[cfg(all(target_os = "macos", any(target_arch = "x86_64", target_arch = "x86")))]
const BINARYEN_X86_64_MACOS_SH: &str = include_str!("../scripts/binaryen-x86_64-macos.sh");
#[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "arm")))]
const BINARYEN_AARCH64_LINUX_SH: &str = include_str!("../scripts/binaryen-aarch64-linux.sh");
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "x86")))]
const BINARYEN_X86_64_LINUX_SH: &str = include_str!("../scripts/binaryen-x86_64-linux.sh");

const IMAGE_EXIF_TOOL_SH: &str = include_str!("../scripts/Image-ExifTool.sh");

use clap::builder::PossibleValue;

#[derive(Clone, Debug, PartialOrd, PartialEq)]
pub enum Fix {
    All,
    Rust,
    Wasm,
    WasmOpt,
    Exiftool,
}

impl clap::ValueEnum for Fix {
    fn value_variants<'a>() -> &'a [Self] {
        &[
            Self::All,
            Self::Rust,
            Self::Wasm,
            Self::WasmOpt,
            Self::Exiftool,
        ]
    }

    fn to_possible_value(&self) -> Option<PossibleValue> {
        match self {
            Self::All => Some(PossibleValue::new("all")),
            Self::Rust => Some(PossibleValue::new("rust")),
            Self::Wasm => Some(PossibleValue::new("wasm")),
            Self::WasmOpt => Some(PossibleValue::new("wasm-opt")),
            Self::Exiftool => Some(PossibleValue::new("exiftool")),
        }
    }
}

pub fn doctor(fix: &[Fix]) -> anyhow::Result<()> {
    let fix_all = fix.contains(&Fix::All);

    let installed_components = installed_components()?;

    let mut rustup_installed = false;

    for component in &installed_components {
        if component.contains("rustup") {
            rustup_installed = true;
        }
    }

    if !rustup_installed {
        install_rust()?;
    }

    if installed_components.contains(&"rustup-1.29.0".into()) {
        tracing::info!("rustup up to date!");
    } else if fix.contains(&Fix::Rust) || fix_all {
        update_rustup()?;
    } else {
        tracing::error!("rustup-1.29.0 is not installed");
    }

    if installed_components.contains(&"cargo-1.95.0".into()) {
        tracing::info!("cargo up to date!");
    } else if fix.contains(&Fix::Rust) || fix_all {
        update_cargo()?;
    } else {
        tracing::error!("cargo-1.95.0 is not installed");
    }

    if fix.contains(&Fix::Wasm) || fix_all {
        add_wasm_targets()?;
    }

    if installed_components.contains(&"wasm-opt-129".into()) {
        tracing::info!("wasm-opt up to date!");
    } else if fix.contains(&Fix::WasmOpt) || fix_all {
        install_wasm_opt()?;
    } else {
        tracing::error!("wasm-opt-129 is not installed");
    }

    if installed_components.contains(&"exiftool-13.58".into()) {
        tracing::info!("exiftool up to date!");
    } else if fix.contains(&Fix::Exiftool) || fix_all {
        install_exiftool()?;
    } else {
        tracing::error!("exiftool-13.58 is not installed");
    }

    Ok(())
}

#[allow(clippy::missing_panics_doc)]
pub fn installed_components() -> anyhow::Result<Vec<String>> {
    tracing::info!("checking host for installed components...");

    let mut list = Vec::new();

    if let Ok(output) = Command::new("rustup").args(["--version"]).output()
        && output.status.success()
        && let Ok(stdout) = std::str::from_utf8(&output.stdout)
        && let Some(version) = stdout.split(' ').nth(1)
    {
        list.push(format!("rustup-{version}"));
    }

    if let Ok(output) = Command::new("cargo").args(["--version"]).output()
        && output.status.success()
        && let Ok(stdout) = std::str::from_utf8(&output.stdout)
        && let Some(version) = stdout.split(' ').nth(1)
    {
        list.push(format!("cargo-{version}"));
    }

    let wasm_opt_path = home_dir()
        .expect("home dir doesn't exist")
        .join(".ordinary")
        .join("bin")
        .join("wasm-opt");

    if let Ok(output) = Command::new(wasm_opt_path).args(["--version"]).output()
        && output.status.success()
        && let Ok(stdout) = std::str::from_utf8(&output.stdout)
        && let Some(version) = stdout.split(' ').nth(2)
    {
        list.push(format!("wasm-opt-{version}"));
    }

    let exiftool_path = home_dir()
        .expect("home dir doesn't exist")
        .join(".ordinary")
        .join("bin")
        .join("exiftool")
        .join("exiftool");

    if let Ok(output) = Command::new(exiftool_path).args(["-ver"]).output()
        && output.status.success()
        && let Ok(stdout) = std::str::from_utf8(&output.stdout)
    {
        list.push(format!("exiftool-{}", stdout.trim()));
    }

    if let Ok(output) = Command::new("pnpm").args(["--version"]).output()
        && output.status.success()
        && let Ok(version) = std::str::from_utf8(&output.stdout)
    {
        let mut out = format!("pnpm-{version}");

        out.pop();
        list.push(out);
    }

    for item in &list {
        tracing::info!("lang '{}' components installed!", item);
    }

    Ok(list)
}

pub fn install_rust() -> anyhow::Result<()> {
    tracing::info!("installing rust...");

    match Command::new("sh").args(["-c", RUST_SH]).output() {
        Ok(output) => {
            trace_stdio(&output)?;
        }
        Err(err) => {
            tracing::error!("failed to install rust: {}", err);
        }
    }

    Ok(())
}

pub fn update_rustup() -> anyhow::Result<()> {
    tracing::info!("updating rustup...");

    match Command::new("rustup").args(["self", "update"]).output() {
        Ok(output) => {
            trace_stdio(&output)?;
        }
        Err(err) => {
            tracing::error!("failed to update rustup: {}", err);
        }
    }

    Ok(())
}

pub fn update_cargo() -> anyhow::Result<()> {
    tracing::info!("updating cargo...");

    match Command::new("rustup").arg("update").output() {
        Ok(output) => {
            trace_stdio(&output)?;
        }
        Err(err) => {
            tracing::error!("failed to update cargo: {}", err);
        }
    }

    Ok(())
}

pub fn add_wasm_targets() -> anyhow::Result<()> {
    tracing::info!("adding rustup targets 'wasm32-wasip1' and 'wasm32-unknown-unknown'...");

    match Command::new("rustup")
        .args(["target", "add", "wasm32-wasip1", "wasm32-unknown-unknown"])
        .output()
    {
        Ok(output) => {
            trace_stdio(&output)?;
        }
        Err(err) => {
            tracing::error!("failed to add wasm targets: {}", err);
        }
    }

    Ok(())
}

pub fn install_wasm_opt() -> anyhow::Result<()> {
    tracing::info!("installing wasm-opt...");

    #[cfg(all(target_os = "macos", any(target_arch = "aarch64", target_arch = "arm")))]
    let script = BINARYEN_ARM64_MACOS_SH;
    #[cfg(all(target_os = "macos", any(target_arch = "x86_64", target_arch = "x86")))]
    let script = BINARYEN_X86_64_MACOS_SH;
    #[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "arm")))]
    let script = BINARYEN_AARCH64_LINUX_SH;
    #[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "x86")))]
    let script = BINARYEN_X86_64_LINUX_SH;

    match Command::new("sh").args(["-c", script]).output() {
        Ok(output) => {
            trace_stdio(&output)?;
        }
        Err(err) => {
            tracing::error!("failed to install wasm-opt: {}", err);
        }
    }

    Ok(())
}

pub fn install_exiftool() -> anyhow::Result<()> {
    tracing::info!("installing exiftool...");

    match Command::new("sh").args(["-c", IMAGE_EXIF_TOOL_SH]).output() {
        Ok(output) => {
            trace_stdio(&output)?;
        }
        Err(err) => {
            tracing::error!("failed to install exiftool: {}", err);
        }
    }

    Ok(())
}

fn trace_stdio(output: &Output) -> anyhow::Result<()> {
    for line in std::str::from_utf8(&output.stdout)?.split('\n') {
        tracing::info!(stdout = true, "{line}");
    }

    for line in std::str::from_utf8(&output.stderr)?.split('\n') {
        tracing::info!(stderr = true, "{line}");
    }

    Ok(())
}
