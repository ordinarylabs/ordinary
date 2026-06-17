// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use std::env::home_dir;
use std::fs;
use std::path::Path;
use std::process::Command;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo::rustc-check-cfg=cfg(tracing_unstable)");

    if std::env::var("DOCS_RS").is_err() {
        // ?? running cargo from build.rs blocks when using `cross`
        if std::env::var("CROSS_TOOLCHAIN_PREFIX").is_err() {
            Command::new("rustup")
                .args(["target", "add", "wasm32-unknown-unknown"])
                .output()?;

            Command::new("cargo")
                .args([
                    "build",
                    "--release",
                    "--lib",
                    "--target",
                    "wasm32-unknown-unknown",
                    "--manifest-path",
                    "static/v1/Cargo.toml",
                ])
                .output()?;
        }

        wasm_bindgen_cli::wasm_bindgen::run_cli_with_args([
            "wasm-bindgen",
            "static/v1/target/wasm32-unknown-unknown/release/client.wasm",
            "--out-dir",
            "static/v1/wasm",
            "--typescript",
            "--omit-default-module-path",
            "--target",
            "web",
        ])?;

        let remove_block = r#"

    if (module_or_path !== undefined) {
        if (Object.getPrototypeOf(module_or_path) === Object.prototype) {
            ({module_or_path} = module_or_path)
        } else {
            console.warn('using deprecated parameters for the initialization function; pass a single object instead')
        }
    }


    const imports = __wbg_get_imports();

    if (typeof module_or_path === 'string' || (typeof Request === 'function' && module_or_path instanceof Request) || (typeof URL === 'function' && module_or_path instanceof URL)) {
        module_or_path = fetch(module_or_path);
    }"#;

        let wasm_gen_path = Path::new("static").join("v1").join("wasm");
        let wasm_client_js_path = wasm_gen_path.join("client.js");
        let mut client_js = fs::read_to_string(&wasm_client_js_path)?;
        client_js = client_js.replace(remove_block, "    const imports = __wbg_get_imports();");
        fs::write(wasm_client_js_path, client_js.as_bytes())?;

        let bin_path = home_dir()
            .expect("home dir doesn't exist")
            .join(".ordinary")
            .join("bin");

        let wasm_opt_path = bin_path.join("wasm-opt");

        if !wasm_opt_path.exists() {
            println!(
                "wasm-opt not installed at {} (built WASM modules will not be further optimized) - for install, run `ordinary doctor --fix wasm-opt`",
                wasm_opt_path.display()
            );
        } else {
            Command::new(&wasm_opt_path)
                .args([
                    "--all-features",
                    "static/v1/wasm/client_bg.wasm",
                    "-o",
                    "static/v1/wasm/client_bg.wasm",
                    "-Oz",
                ])
                .output()?;
        }

        if Command::new("esbuild")
            .arg("--version")
            .output()?
            .status
            .success()
        {
            Command::new("sh").args(["-c", "esbuild static/v1/js/index.js --bundle --minify --outfile=generated/v1/js/index.js --target=es2020 --format=esm"]).output()?;
        }

        let generated_wasm_dir = Path::new("generated").join("v1").join("wasm");
        fs::create_dir_all(&generated_wasm_dir)?;

        let source_wasm_path = Path::new("static")
            .join("v1")
            .join("wasm")
            .join("client_bg.wasm");
        fs::copy(source_wasm_path, generated_wasm_dir.join("client.wasm"))?;

        let v1_img_dir = Path::new("generated").join("v1").join("img");
        fs::create_dir_all(&v1_img_dir)?;

        fs::copy(
            Path::new("static").join("v1").join("img").join("px.png"),
            v1_img_dir.join("px.png"),
        )?;
    }

    Ok(())
}
