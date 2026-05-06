// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use std::process::Command;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo::rustc-check-cfg=cfg(tracing_unstable)");

    if Command::new("esbuild")
        .arg("--version")
        .output()?
        .status
        .success()
    {
        Command::new("sh").args(["-c", "esbuild static/v1/js/index.js --bundle --minify --outfile=generated/v1/js/index.js --target=es2020 --format=esm"]).output()?;
    }

    Ok(())
}
