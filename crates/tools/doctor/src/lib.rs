#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![expect(clippy::missing_errors_doc)]

// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use std::env::home_dir;
use std::process::{Command, Output};

const RUST_SH: &str = include_str!("../scripts/rust.sh");

const IMAGE_EXIF_TOOL_SH: &str = include_str!("../scripts/Image-ExifTool.sh");

use clap::builder::PossibleValue;
use ordinary_config::ORDINARY_DIRNAME;
use tracing::instrument;

#[derive(Clone, Debug, PartialOrd, PartialEq)]
pub enum Fix {
    All,
    Rust,
    Wasm,
    C,
    Go,
    Lua,
    Js,
    Exiftool,
}

impl clap::ValueEnum for Fix {
    fn value_variants<'a>() -> &'a [Self] {
        &[
            Self::All,
            Self::Rust,
            Self::Wasm,
            Self::C,
            Self::Go,
            Self::Lua,
            Self::Js,
            Self::Exiftool,
        ]
    }

    fn to_possible_value(&self) -> Option<PossibleValue> {
        match self {
            Self::All => Some(PossibleValue::new("all")),
            Self::Rust => Some(PossibleValue::new("rust")),
            Self::Wasm => Some(PossibleValue::new("wasm")),
            Self::C => Some(PossibleValue::new("c")),
            Self::Go => Some(PossibleValue::new("go")),
            Self::Lua => Some(PossibleValue::new("lua")),
            Self::Js => Some(PossibleValue::new("js")),
            Self::Exiftool => Some(PossibleValue::new("exiftool")),
        }
    }
}

#[expect(clippy::too_many_lines)]
#[instrument(skip_all, name = "doctor")]
pub fn doctor(fix: &[Fix]) -> anyhow::Result<()> {
    let fix_all = fix.contains(&Fix::All);

    let installed_components = installed_components()?;

    let mut rustup_installed = false;

    let mut wasm32_wasip2_installed = false;
    let mut wasm32_unknown_unknown_installed = false;

    let mut wasi_sdk_installed = false;

    for component in &installed_components {
        if component.contains("rustup") {
            rustup_installed = true;
        }

        if component.contains("wasm32-wasip2") {
            wasm32_wasip2_installed = true;
        }

        if component.contains("wasm32-unknown-unknown") {
            wasm32_unknown_unknown_installed = true;
        }
    }

    let rust_span = tracing::info_span!("rust");
    rust_span.in_scope(|| {
        if !rustup_installed && fix.contains(&Fix::Rust) || fix_all {
            install_rust()?;
        }

        if installed_components.contains(&"rustup-1.29.0".into()) {
            tracing::info!("rustup up to date!");
        } else if fix.contains(&Fix::Rust) || fix_all {
            update_rustup()?;
        } else {
            tracing::error!("rustup-1.29.0 is not installed");
        }

        if installed_components.contains(&"cargo-1.100.1".into()) {
            tracing::info!("cargo up to date!");
        } else if fix.contains(&Fix::Rust) || fix_all {
            update_cargo()?;
        } else {
            tracing::error!("cargo-1.100.1 is not installed");
        }

        anyhow::Ok(())
    })?;
    drop(rust_span);

    let wasm_span = tracing::info_span!("wasm");
    wasm_span.in_scope(|| {
        if wasm32_wasip2_installed && wasm32_unknown_unknown_installed {
            tracing::info!("WASM components installed!");
        } else if fix.contains(&Fix::Wasm) || fix_all {
            add_wasm_targets()?;
        } else {
            tracing::error!("some WASM components not installed");
        }

        anyhow::Ok(())
    })?;
    drop(wasm_span);

    let c_span = tracing::info_span!("c");
    c_span.in_scope(|| {
        if installed_components.contains(&"wit-bindgen-cli-0.61.1".into()) {
            tracing::info!("wit-bindgen-cli up to date!");
        } else if fix.contains(&Fix::C) || fix_all {
            install_wit_bindgen_cli()?;
        } else {
            tracing::error!("wit-bindgen-cli-0.61.1 is not installed");
        }

        if wasi_sdk_installed || installed_components.contains(&"wasi-sdk-34.0".into()) {
            tracing::info!("wasi-sdk up to date!");
            wasi_sdk_installed = true;
        } else if fix.contains(&Fix::C) || fix_all {
            install_wasi_sdk()?;
            wasi_sdk_installed = true;
        } else {
            tracing::error!("wasi-sdk-34.0 is not installed");
        }

        anyhow::Ok(())
    })?;
    drop(c_span);

    let go_span = tracing::info_span!("go");
    go_span.in_scope(|| {
        if installed_components.contains(&"componentize-go-0.4.1".into()) {
            tracing::info!("componentize-go is up to date!");
            if let Ok(output) = Command::new("go").args(["version"]).output()
                && !output.status.success()
            {
                tracing::warn!(
                    "you will need to install Go yourself at https://go.dev/doc/install"
                );
            }
        } else if (fix.contains(&Fix::Go) && installed_components.contains(&"cargo-1.100.1".into()))
            || fix_all
        {
            install_componentize_go()?;
            if let Ok(output) = Command::new("go").args(["version"]).output()
                && !output.status.success()
            {
                tracing::warn!(
                    "you will need to install Go yourself at https://go.dev/doc/install"
                );
            }
        } else {
            tracing::error!("componentize-go is not installed");
        }

        anyhow::Ok(())
    })?;
    drop(go_span);

    let lua_span = tracing::info_span!("lua");
    lua_span.in_scope(|| {
        if wasi_sdk_installed || installed_components.contains(&"wasi-sdk-34.0".into()) {
            tracing::info!("wasi-sdk up to date!");
            wasi_sdk_installed = true;
        } else if fix.contains(&Fix::Lua) || fix_all {
            install_wasi_sdk()?;
            wasi_sdk_installed = true;
        } else {
            tracing::error!("wasi-sdk-34.0 is not installed");
        }

        anyhow::Ok(())
    })?;
    drop(lua_span);

    let js_span = tracing::info_span!("js");
    js_span.in_scope(|| {
        if installed_components.contains(&"volta-2.0.2".into()) {
            tracing::info!("volta is up to date!");
        } else if (fix.contains(&Fix::Js)) || fix_all {
            install_volta()?;
        } else {
            tracing::info!("volta is not installed");
        }

        if installed_components.contains(&"pnpm-11.1.3".into()) {
            tracing::info!("pnpm is up to date!");
        } else if (fix.contains(&Fix::Js)) || fix_all {
            install_pnpm()?;
        } else {
            tracing::info!("pnpm is not installed");
        }

        if installed_components.contains(&"jco-1.32.1".into()) {
            tracing::info!("jso is up to date!");
        } else if (fix.contains(&Fix::Js)) || fix_all {
            install_jco()?;
        } else {
            tracing::info!("jso is not installed");
        }

        if installed_components.contains(&"componentize-js-0.22.0".into()) {
            tracing::info!("componentize-js is up to date!");
        } else if (fix.contains(&Fix::Js)) || fix_all {
            install_componentize_js()?;
        } else {
            tracing::info!("componentize-js is not installed");
        }

        anyhow::Ok(())
    })?;
    drop(js_span);

    if installed_components.contains(&"exiftool-13.58".into()) {
        tracing::info!("exiftool up to date!");
    } else if fix.contains(&Fix::Exiftool) || fix_all {
        install_exiftool()?;
    } else {
        tracing::error!("exiftool-13.58 is not installed");
    }

    Ok(())
}

#[expect(clippy::missing_panics_doc, clippy::too_many_lines)]
pub fn installed_components() -> anyhow::Result<Vec<String>> {
    tracing::info!("checking for installed components...");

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

    if let Ok(output) = Command::new("rustup")
        .args(["target", "list", "--installed"])
        .output()
        && output.status.success()
        && let Ok(stdout) = std::str::from_utf8(&output.stdout)
    {
        for target in stdout.split('\n') {
            if matches!(target, "wasm32-wasip2" | "wasm32-unknown-unknown") {
                list.push(format!("target-{target}"));
            }
        }
    }

    if let Ok(output) = Command::new("wit-bindgen").args(["--version"]).output()
        && output.status.success()
        && let Ok(stdout) = std::str::from_utf8(&output.stdout)
        && let Some(version) = stdout.split(' ').nth(1)
        && let Some(version) = version.split('\n').next()
    {
        list.push(format!("wit-bindgen-cli-{version}"));
    }

    if let Ok(output) = Command::new("sh")
        .args(["-c", "cat ~/.ordinary/wasi-sdk/VERSION"])
        .output()
        && output.status.success()
        && let Ok(stdout) = std::str::from_utf8(&output.stdout)
        && let Some(version) = stdout.split('\n').next()
    {
        list.push(format!("wasi-sdk-{version}"));
    }

    if let Ok(output) = Command::new("componentize-go").args(["--version"]).output()
        && output.status.success()
        && let Ok(stdout) = std::str::from_utf8(&output.stdout)
        && let Some(version) = stdout.split(' ').nth(1)
    {
        let mut out = format!("componentize-go-{version}");

        out.pop();
        list.push(out);
    }

    if let Ok(output) = Command::new("volta").args(["--version"]).output()
        && output.status.success()
        && let Ok(version) = std::str::from_utf8(&output.stdout)
    {
        let mut out = format!("volta-{version}");

        out.pop();
        list.push(out);
    }

    if let Ok(output) = Command::new("pnpm").args(["--version"]).output()
        && output.status.success()
        && let Ok(version) = std::str::from_utf8(&output.stdout)
    {
        let mut out = format!("pnpm-{version}");

        out.pop();
        list.push(out);
    }

    if let Ok(output) = Command::new("jco").args(["--version"]).output()
        && output.status.success()
        && let Ok(version) = std::str::from_utf8(&output.stdout)
    {
        let mut out = format!("jco-{version}");

        out.pop();
        list.push(out);
    }

    if let Ok(output) = Command::new("componentize-js").args(["--version"]).output()
        && output.status.success()
        && let Ok(version) = std::str::from_utf8(&output.stdout)
    {
        let mut out = format!("componentize-js-{version}");

        out.pop();
        list.push(out);
    }

    let exiftool_path = home_dir()
        .expect("home dir doesn't exist")
        .join(ORDINARY_DIRNAME)
        .join("bin")
        .join("exiftool")
        .join("exiftool");

    if let Ok(output) = Command::new(exiftool_path).args(["-ver"]).output()
        && output.status.success()
        && let Ok(stdout) = std::str::from_utf8(&output.stdout)
    {
        list.push(format!("exiftool-{}", stdout.trim()));
    }

    for item in &list {
        tracing::info!("'{}' component installed!", item);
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
    tracing::info!("adding rustup targets 'wasm32-wasip2' and 'wasm32-unknown-unknown'...");

    match Command::new("rustup")
        .args([
            "target",
            "add",
            "wasm32-wasip1",
            "wasm32-wasip2",
            "wasm32-unknown-unknown",
        ])
        .output()
    {
        Ok(output) => {
            trace_stdio(&output)?;
        }
        Err(err) => {
            tracing::error!("failed to add wasm targets: {}", err);
        }
    }

    tracing::info!("installing wac-cli (https://github.com/bytecodealliance/wac)");
    match Command::new("cargo").args(["install", "wac-cli"]).output() {
        Ok(output) => {
            trace_stdio(&output)?;
        }
        Err(err) => {
            tracing::error!("failed to install wac-cli: {}", err);
        }
    }

    Ok(())
}

pub fn install_wit_bindgen_cli() -> anyhow::Result<()> {
    tracing::info!("installing wit-bindgen-cli...");

    match Command::new("cargo")
        .args(["install", "wit-bindgen-cli"])
        .output()
    {
        Ok(output) => {
            trace_stdio(&output)?;
        }
        Err(err) => {
            tracing::error!(%err, "failed to install wit-bindgen-cli");
        }
    }

    Ok(())
}

const WASI_SDK_VERSION: &str = "34";
const WASI_SDK_VERSION_FULL: &str = "34.0";
#[cfg(any(target_arch = "arm", target_arch = "aarch64"))]
const WASI_SDK_ARCH: &str = "arm64";
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
const WASI_SDK_ARCH: &str = "x86_64";
#[cfg(target_arch = "riscv64")]
const WASI_SDK_ARCH: &str = "riscv64";
#[cfg(all(
    not(target_arch = "riscv64"),
    not(target_arch = "x86"),
    not(target_arch = "x86_64"),
    not(target_arch = "arm"),
    not(target_arch = "aarch64")
))]
const WASI_SDK_ARCH: &str = "NOT_SUPPORTED";
#[cfg(target_os = "macos")]
const WASI_SDK_OS: &str = "macos";
#[cfg(target_os = "linux")]
const WASI_SDK_OS: &str = "linux";
#[cfg(all(not(target_os = "linux"), not(target_os = "macos")))]
const WASI_SDK_OS: &str = "NOT_SUPPORTED";

pub fn install_wasi_sdk() -> anyhow::Result<()> {
    tracing::info!("installing wit-bindgen-cli...");

    match Command::new("sh")
        .args([
            "-c",
            &format!(
                r"
                curl -LO https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-{WASI_SDK_VERSION}/wasi-sdk-{WASI_SDK_VERSION_FULL}-{WASI_SDK_ARCH}-{WASI_SDK_OS}.tar.gz
                tar xvf wasi-sdk-{WASI_SDK_VERSION_FULL}-{WASI_SDK_ARCH}-{WASI_SDK_OS}.tar.gz
                mv wasi-sdk-{WASI_SDK_VERSION_FULL}-{WASI_SDK_ARCH}-{WASI_SDK_OS} ~/.ordinary/wasi-sdk
                "),
        ])
        .output()
    {
        Ok(output) => {
            trace_stdio(&output)?;
        }
        Err(err) => {
            tracing::error!(%err, "failed to install wit-bindgen-cli");
        }
    }

    Ok(())
}

pub fn install_componentize_go() -> anyhow::Result<()> {
    tracing::info!("installing componentize-go...");

    match Command::new("cargo")
        .args([
            "install",
            "--git",
            "https://github.com/bytecodealliance/componentize-go",
        ])
        .output()
    {
        Ok(output) => {
            trace_stdio(&output)?;
        }
        Err(err) => {
            tracing::error!(%err, "failed to install componentize-go");
        }
    }

    Ok(())
}

pub fn install_volta() -> anyhow::Result<()> {
    tracing::info!("installing volta...");

    match Command::new("curl")
        .args([
            "--proto",
            "'=https'",
            "--tlsv1.2",
            "-sSf",
            "https://get.volta.sh",
            "|",
            "sh",
        ])
        .output()
    {
        Ok(output) => {
            trace_stdio(&output)?;
        }
        Err(err) => {
            tracing::error!(%err, "failed to install volta");
        }
    }

    Ok(())
}

pub fn install_node() -> anyhow::Result<()> {
    tracing::info!("installing node...");

    match Command::new("volta").args(["install", "node"]).output() {
        Ok(output) => {
            trace_stdio(&output)?;
        }
        Err(err) => {
            tracing::error!(%err, "failed to install node");
        }
    }

    Ok(())
}

pub fn install_pnpm() -> anyhow::Result<()> {
    tracing::info!("installing pnpm...");

    match Command::new("volta").args(["install", "pnpm"]).output() {
        Ok(output) => {
            trace_stdio(&output)?;
        }
        Err(err) => {
            tracing::error!(%err, "failed to install pnpm");
        }
    }

    Ok(())
}

pub fn install_jco() -> anyhow::Result<()> {
    tracing::info!("installing jco...");

    match Command::new("pnpm")
        .args(["install", "-g", "@bytecodealliance/jco"])
        .output()
    {
        Ok(output) => {
            trace_stdio(&output)?;
        }
        Err(err) => {
            tracing::error!(%err, "failed to install jco");
        }
    }

    Ok(())
}

pub fn install_componentize_js() -> anyhow::Result<()> {
    tracing::info!("installing componentize-js...");

    match Command::new("pnpm")
        .args(["install", "-g", "@bytecodealliance/componentize-js"])
        .output()
    {
        Ok(output) => {
            trace_stdio(&output)?;
        }
        Err(err) => {
            tracing::error!(%err, "failed to install componentize-js");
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
