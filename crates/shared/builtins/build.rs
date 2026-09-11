// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use std::fs;
use std::fs::read_to_string;
use std::path::Path;
use std::process::Command;
use anyhow::{Context};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo::rustc-check-cfg=cfg(tracing_unstable)");

    if std::env::var("DOCS_RS").is_err() {
        // ?? running cargo from build.rs blocks when using `cross
        if std::env::var("ORDINARY_BUILD_SKIP_WASM32_UNKNOWN_UNKNOWN").is_err() {
            Command::new("rustup")
                .args(["target", "add", "wasm32-unknown-unknown"])
                .output()
                .with_context(|| "failed to add target wasm32-unknown-unknown")?;
 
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
                .output()
                .with_context(||"failed to build static/v1 for target wasm32-unknown-unknown")?;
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
        let mut client_js = read_to_string(&wasm_client_js_path)?;
        client_js = client_js.replace(remove_block, "    const imports = __wbg_get_imports();");
        fs::write(wasm_client_js_path, client_js.as_bytes())?;

        if Command::new("esbuild")
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
        {
            Command::new("sh").args(["-c", "esbuild static/app/v1/js/index.js --bundle --minify --outfile=generated/app/v1/js/index.js --target=es2020 --format=esm"]).output()?;
            Command::new("sh").args(["-c", "esbuild static/api/js/index.js --bundle --minify --outfile=generated/api/js/index.js --target=es2020 --format=esm"]).output()?;
        } else {
            println!("esbuild is not installed. looking for prebuilt artifact...");
        }

        let generated_wasm_dir = Path::new("generated").join("v1").join("wasm");
        fs::create_dir_all(&generated_wasm_dir)?;

        let source_wasm_path = Path::new("static")
            .join("v1")
            .join("wasm")
            .join("client_bg.wasm");
        fs::copy(source_wasm_path, generated_wasm_dir.join("client.wasm"))?;

        let v1_img_dir = Path::new("generated").join("img");
        fs::create_dir_all(&v1_img_dir)?;

        fs::copy(
            Path::new("static").join("img").join("px.png"),
            v1_img_dir.join("px.png"),
        )?;

        let host_src_dir = Path::new("static").join("api");
        let host_dest_dir = Path::new("generated").join("api");
        fs::create_dir_all(&host_dest_dir)?;

        for html_file in [
            "header.html",
            "footer.html",
            "index.html",
            "login.html",
            "register.html",
        ] {
            let html_path = host_src_dir.join(html_file);
            let html_string = read_to_string(&html_path)?;
            let minified = ordinary_build_utils::html::minify(&html_string)?;

            let csp_hashes = ordinary_build_utils::csp::for_html(&minified, true, true);
            let csp = if csp_hashes.is_empty() {
                "default-src 'self'; upgrade-insecure-requests; report-to csp".to_string()
            } else {
                format!(
                    "default-src 'self'; {csp_hashes}; upgrade-insecure-requests; report-to csp"
                )
            };

            fs::write(host_dest_dir.join(format!("{html_file}.csp")), csp)?;
            fs::write(host_dest_dir.join(html_file), minified)?;
        }

        let host_css_path = host_src_dir.join("styles.css");
        let host_css_string = read_to_string(host_css_path)?;
        let minified_css = ordinary_build_utils::css::minify(&host_css_string)?;
        fs::write(host_dest_dir.join("styles.css"), minified_css)?;

        fs::copy(
            host_src_dir.join("favicon.svg"),
            host_dest_dir.join("favicon.svg"),
        )?;
    }

    Ok(())
}
