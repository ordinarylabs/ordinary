// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

mod add;

pub use add::add;
use askama::Template;
use fs_err::create_dir_all;
use heck::ToKebabCase;
use ordinary_config::LanguageToolchain;
use std::path::Path;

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

pub fn generate_component(
    name: &str,
    toolchain: &LanguageToolchain,
    extension_dir: &Path,
) -> anyhow::Result<()> {
    match toolchain {
        LanguageToolchain::Rs => {
            let component_path = extension_dir.join("src");
            create_dir_all(&component_path)?;

            fs_err::write(
                component_path.join("lib.rs"),
                RustSrcLibRs { name }.render()?.as_bytes(),
            )?;

            fs_err::write(
                extension_dir.join("Cargo.toml"),
                RustCargoToml {
                    name: &name.to_kebab_case(),
                }
                .render()?
                .as_bytes(),
            )?;
        }
        _ => todo!("remaining lang toolchains"),
    }

    Ok(())
}
