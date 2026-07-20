// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use askama::Template;
use ordinary_config::ManagedTemplate;
use std::path::Path;
mod add;
mod eject;

pub use add::*;
pub use eject::*;

static GENERATOR: &str = concat!("ordinary/", env!("CARGO_PKG_VERSION"));

const COMPONENT_WIT: &str = include_str!("templates/component/component.wit");
const CARGO_TOML: &str = include_str!("templates/component/Freight.toml");

#[derive(Template)]
#[template(path = "build.sh")]
struct BuildSh<'a> {
    name: &'a str,
    eject: bool,
}

#[derive(Template)]
#[template(path = "component/askama.toml")]
struct AskamaToml<'a> {
    name: &'a str,
    eject: bool,
}

#[derive(Template)]
#[template(path = "component/component.trs")]
struct ComponentRs<'a> {
    name: &'a str,
    eject: bool,
    ext: &'a str,
    generator: &'a str,
}

#[must_use]
pub fn file_ext_from_mime(mime: &str) -> &str {
    match mime {
        "text/html" | "text/html; charset=utf-8" => "html",
        "text/xml" | "application/rss+xml" => "xml",
        "text/plain" | "text/plain; charset=utf-8" => "txt",
        _ => "",
    }
}

#[allow(clippy::similar_names)]
pub fn generate_component(
    name: &str,
    managed: &ManagedTemplate,
    eject: bool,
    template_dir: &Path,
    template_hidden_dir: &Path,
    file_ext: &str,
) -> anyhow::Result<()> {
    let component_path = if eject {
        template_dir.join("component")
    } else {
        template_hidden_dir.join("component")
    };

    fs_err::create_dir_all(&component_path)?;

    match managed {
        ManagedTemplate::V2RustAskama => {
            fs_err::write(
                component_path.join("askama.toml"),
                AskamaToml { name, eject }.render()?.as_bytes(),
            )?;

            fs_err::write(
                component_path.join("component.rs"),
                ComponentRs {
                    name,
                    eject,
                    ext: file_ext,
                    generator: GENERATOR,
                }
                .render()?
                .as_bytes(),
            )?;

            fs_err::write(
                component_path.join("component.wit"),
                COMPONENT_WIT.as_bytes(),
            )?;

            fs_err::write(component_path.join("Cargo.toml"), CARGO_TOML.as_bytes())?;
        }
    }

    let build_sh_path = if eject {
        template_dir.join("build.sh")
    } else {
        template_hidden_dir.join("build.sh")
    };

    fs_err::write(build_sh_path, BuildSh { name, eject }.render()?.as_bytes())?;
    Ok(())
}
