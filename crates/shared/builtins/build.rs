// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use anyhow::Context;
use fs_err::{copy, create_dir_all, read_dir, read_to_string, write};
use std::path::Path;
use std::process::Command;

/// (entry point, bundled output)
const JS_BUNDLES: &[(&str, &str)] = &[
    ("static/app/v1/js/index.js", "generated/app/v1/js/index.js"),
    ("static/host/js/auth.ts", "generated/host/js/auth.js"),
    ("static/host/js/events.ts", "generated/host/js/events.js"),
    ("static/host/js/console.ts", "generated/host/js/console.js"),
    (
        "static/host/js/embedded.ts",
        "generated/host/js/embedded.js",
    ),
    ("static/host/js/wrapper.ts", "generated/host/js/wrapper.js"),
    ("static/host/js/main.ts", "generated/host/js/main.js"),
];

fn main() -> anyhow::Result<()> {
    println!("cargo::rustc-check-cfg=cfg(tracing_unstable)");

    if std::env::var("DOCS_RS").is_err() {
        // ?? running cargo from build.rs blocks when using `cross
        if std::env::var("ORDINARY_BUILD_SKIP_WASM32_UNKNOWN_UNKNOWN").is_err() {
            run("rustup", &["target", "add", "wasm32-unknown-unknown"])
                .context("failed to add target wasm32-unknown-unknown")?;

            run(
                "cargo",
                &[
                    "build",
                    "--release",
                    "--lib",
                    "--target",
                    "wasm32-unknown-unknown",
                    "--manifest-path",
                    "static/v1/Cargo.toml",
                ],
            )
            .context("failed to build static/v1 for target wasm32-unknown-unknown")?;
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
        write(wasm_client_js_path, client_js.as_bytes())?;

        if run("esbuild", &["--version"]).is_ok() {
            for &(entry, outfile) in JS_BUNDLES {
                esbuild(entry, outfile)?;
            }
        } else {
            for &(_, outfile) in JS_BUNDLES {
                anyhow::ensure!(
                    Path::new(outfile).exists(),
                    "esbuild is not installed or not on PATH and {outfile} is missing"
                );
            }
            println!("cargo::warning=esbuild not found; using generated JS bundles instead");
        }

        let generated_wasm_dir = Path::new("generated").join("v1").join("wasm");
        create_dir_all(&generated_wasm_dir)?;

        let source_wasm_path = Path::new("static")
            .join("v1")
            .join("wasm")
            .join("client_bg.wasm");
        copy(source_wasm_path, generated_wasm_dir.join("client.wasm"))?;

        let v1_img_dir = Path::new("generated").join("img");
        create_dir_all(&v1_img_dir)?;

        copy(
            Path::new("static").join("img").join("px.png"),
            v1_img_dir.join("px.png"),
        )?;

        let host_src_dir = Path::new("static").join("host");
        let host_dest_dir = Path::new("generated").join("host");
        create_dir_all(&host_dest_dir)?;

        let mut html_files = vec![];

        if host_src_dir.exists()
            && host_src_dir.is_dir()
            && let Ok(read_dir) = read_dir(&host_src_dir)
        {
            for entry in read_dir {
                let Ok(entry) = entry else {
                    continue;
                };

                let path = entry.path();
                if path.is_file()
                    && let Some(ext) = path.extension()
                    && (ext == "html" || ext == "svg")
                    && let Some(file_name) = path.file_name()
                    && let Some(file_str) = file_name.to_str()
                {
                    html_files.push(file_str.to_string());
                }
            }
        }

        for html_file in &html_files {
            let html_path = host_src_dir.join(html_file);
            let html_string = read_to_string(&html_path)?;
            let minified = ordinary_build_utils::html::minify(&html_string)?;

            let csp_hashes = ordinary_build_utils::csp::for_html(&minified, true, true);
            let insecure_csp = if csp_hashes.is_empty() {
                "default-src 'self'; report-to csp".to_string()
            } else {
                format!("default-src 'self'; {csp_hashes}; report-to csp")
            };
            let csp = if csp_hashes.is_empty() {
                "default-src 'self'; upgrade-insecure-requests; report-to csp".to_string()
            } else {
                format!(
                    "default-src 'self'; {csp_hashes}; upgrade-insecure-requests; report-to csp"
                )
            };

            write(
                host_dest_dir.join(format!("{html_file}.insecure.csp")),
                insecure_csp,
            )?;
            write(host_dest_dir.join(format!("{html_file}.csp")), csp)?;
            write(host_dest_dir.join(html_file), minified)?;
        }

        let host_css_path = host_src_dir.join("styles.css");
        let host_css_string = read_to_string(host_css_path)?;
        let minified_css = ordinary_build_utils::css::minify(&host_css_string)?;
        write(host_dest_dir.join("styles.css"), minified_css)?;

        copy(
            host_src_dir.join("favicon.svg"),
            host_dest_dir.join("favicon.svg"),
        )?;
    }

    Ok(())
}

fn run(program: &str, args: &[&str]) -> anyhow::Result<()> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    let out = cmd
        .output()
        .with_context(|| format!("failed to spawn {cmd:?}"))?;
    anyhow::ensure!(
        out.status.success(),
        "{cmd:?} failed ({}):\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(())
}

fn esbuild(entry: &str, outfile: &str) -> anyhow::Result<()> {
    run(
        "esbuild",
        &[
            entry,
            "--bundle",
            "--minify",
            &format!("--outfile={outfile}"),
            "--target=es2020",
            "--format=esm",
            "--external:/auth.js",
            "--external:/events.js",
        ],
    )
    .with_context(|| format!("failed to bundle {entry}"))
}
