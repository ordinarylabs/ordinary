// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use askama::Template;
use fs_err::create_dir_all;
use heck::ToKebabCase;
use ordinary_config::LanguageToolchain;
use std::env;
use std::path::Path;
use std::process::{Command, Output};

mod add;
pub use add::add;
mod remove;
pub use remove::remove;

// Go
const WIT_BINDINGS_GO: &str =
    include_str!("templates/go/pkg/exports/export_ordinary_guest_component/wit_bindings.go");
const ORDINARY_ORDINARY_GO: &str = include_str!("templates/go/pkg/ordinary/ordinary.go");
const COMPONENT_GO_MOD: &str = include_str!("templates/go/component/go.mod");
const COMPONENT_MAIN_GO: &str = include_str!("templates/go/component/main.go");

// Lua
const MAIN_LUA: &str = include_str!("templates/lua/main.lua");

// JS
const SRC_COMPONENT_JS: &str = include_str!("templates/js/src/component.js");

// TS
const SRC_COMPONENT_TS: &str = include_str!("templates/ts/src/component");

// Rust
#[derive(Template)]
#[template(path = "rust/Freight.toml")]
struct RustCargoToml<'a> {
    name: &'a str,
}

#[derive(Template)]
#[template(path = "rust/src/lib.trs")]
struct RustSrcLibRs<'a> {
    name: &'a str,
}

#[derive(Template)]
#[template(path = "rust/templates/template.html")]
struct RustTemplatesTemplateHtml<'a> {
    name: &'a str,
}

#[derive(Template)]
#[template(path = "rust/askama.toml")]
struct RustAskamaToml<'a> {
    name: &'a str,
}

#[derive(Template)]
#[template(path = "c/main.c")]
struct CMainC<'a> {
    name: &'a str,
}

pub fn generate_component(
    name: &str,
    toolchain: &LanguageToolchain,
    function_dir: &Path,
) -> anyhow::Result<()> {
    match toolchain {
        LanguageToolchain::Rs => {
            let component_path = function_dir.join("src");
            create_dir_all(&component_path)?;

            let templates_path = function_dir.join("templates");
            create_dir_all(&templates_path)?;

            fs_err::write(
                component_path.join("lib.rs"),
                RustSrcLibRs { name }.render()?.as_bytes(),
            )?;

            fs_err::write(
                templates_path.join(format!("{name}.html")),
                RustTemplatesTemplateHtml { name }.render()?.as_bytes(),
            )?;

            fs_err::write(
                function_dir.join("askama.toml"),
                RustAskamaToml { name }.render()?.as_bytes(),
            )?;

            fs_err::write(
                function_dir.join("Cargo.toml"),
                RustCargoToml {
                    name: &name.to_kebab_case(),
                }
                .render()?
                .as_bytes(),
            )?;
        }
        LanguageToolchain::C => {
            fs_err::write(
                function_dir.join("main.c"),
                CMainC { name }.render()?.as_bytes(),
            )?;
        }
        LanguageToolchain::Lua => {
            fs_err::write(function_dir.join("main.lua"), MAIN_LUA.as_bytes())?;
        }
        LanguageToolchain::Js => {
            fs_err::write(function_dir.join(".gitignore"), b"node_modules\n")?;

            let init_dir = env::current_dir()?;
            env::set_current_dir(function_dir)?;

            let output = Command::new("sh")
                .args([
                    "-c",
                    &format!("jco scaffold tmp --wit .ordinary/{name}/wit/ --language js --target web && mv tmp/* . && rm -rf wit && rm -rf tmp"),
                ])
                .output()?;
            print_output(&output)?;

            env::set_current_dir(init_dir)?;

            let src_path = function_dir.join("src");
            create_dir_all(&src_path)?;
            fs_err::write(src_path.join("component.js"), SRC_COMPONENT_JS)?;
        }
        LanguageToolchain::Ts => {
            fs_err::write(function_dir.join(".gitignore"), b"node_modules\n")?;

            let init_dir = env::current_dir()?;
            env::set_current_dir(function_dir)?;

            let output = Command::new("sh")
                .args([
                    "-c",
                    &format!("jco scaffold tmp --wit .ordinary/{name}/wit/ --language ts --target web && mv tmp/* . && rm -rf wit && rm -rf tmp"),
                ])
                .output()?;
            print_output(&output)?;

            env::set_current_dir(init_dir)?;

            let src_path = function_dir.join("src");
            create_dir_all(&src_path)?;
            fs_err::write(src_path.join("component.ts"), SRC_COMPONENT_TS)?;
        }
        LanguageToolchain::Go => {
            let pkg_path = function_dir.join("pkg");

            let pkg_ordinary_path = pkg_path.join("ordinary");
            create_dir_all(&pkg_ordinary_path)?;
            fs_err::write(
                pkg_ordinary_path.join("ordinary.go"),
                ORDINARY_ORDINARY_GO.as_bytes(),
            )?;

            let pkg_exports_path = pkg_path.join("exports");
            create_dir_all(pkg_exports_path.join("wit_exports"))?;

            let custom_go_export_path = pkg_exports_path.join("export_ordinary_guest_component");
            create_dir_all(&custom_go_export_path)?;

            fs_err::write(
                custom_go_export_path.join("wit_bindings.go"),
                WIT_BINDINGS_GO.as_bytes(),
            )?;

            let init_dir = env::current_dir()?;
            env::set_current_dir(function_dir.join("pkg"))?;

            let output = Command::new("sh")
                .args([
                    "-c",
                    &format!("go mod init pkg && componentize-go -d ../.ordinary/{name}/wit/ -w 'ordinary:function/component' bindings --output imports --pkg-name pkg/imports --export-pkg-name pkg/exports --format && mv imports/wit_exports exports && go mod tidy"),
                ])
                .output()?;
            print_output(&output)?;

            env::set_current_dir(init_dir)?;

            let component_path = function_dir.join("component");
            create_dir_all(&component_path)?;

            fs_err::write(component_path.join("go.mod"), COMPONENT_GO_MOD.as_bytes())?;
            fs_err::write(component_path.join("main.go"), COMPONENT_MAIN_GO.as_bytes())?;
        }
    }

    Ok(())
}

fn print_output(output: &Output) -> anyhow::Result<()> {
    if output.status.success() {
        for line in std::str::from_utf8(&output.stderr)?.split('\n') {
            if !line.trim().is_empty() {
                tracing::info!(stderr = %line);
            }
        }
    } else {
        for line in std::str::from_utf8(&output.stderr)?.split('\n') {
            if !line.trim().is_empty() {
                tracing::error!(stderr = %line);
            }
        }
    }

    let stdout = std::str::from_utf8(&output.stdout)?;
    if !stdout.is_empty() {
        println!("{stdout}");
    }

    Ok(())
}
