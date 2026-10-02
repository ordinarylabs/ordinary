// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use anyhow::{Error, bail};
use fs_err::create_dir_all;
use ordinary_config::{Bindgen, HostExtensionConfig, NATIVE_REGISTRY};
use std::path::Path;

mod bindgen;
use crate::build::v1::bindgen::{BRIDGE_CARGO_TOML, GUEST_CARGO_TOML, RustBindgenResult};
use bindgen::{EXTENSION_WIT, bindgen};
use ordinary_build_utils::should_build;

#[allow(clippy::too_many_lines)]
pub fn build(
    extension_config: &HostExtensionConfig,
    project_dir: &Path,
    force: bool,
) -> anyhow::Result<()> {
    if let Some(registry) = &extension_config.registry
        && registry == NATIVE_REGISTRY
    {
        return Ok(());
    }

    let project_dir = project_dir.to_owned();

    let (mut extension_config, build_dir) = if let Some(reference) = &extension_config.r#ref {
        let reference_path = project_dir.join(reference);
        let Some(reference_dir) = reference_path.parent() else {
            bail!("no parent dir for reference on extension '{reference}'");
        };

        let mut json_bytes = fs_err::read(&reference_path)?;
        let extension_config: HostExtensionConfig =
            simd_json::from_slice(json_bytes.as_mut_slice())?;

        (extension_config, reference_dir.to_owned())
    } else {
        (extension_config.clone(), project_dir.clone())
    };

    extension_config.load_bindgen();
    let name = extension_config.name_validated().to_owned();

    let span = tracing::info_span!(
        "ext",
        %name,
    );

    span.in_scope(|| {
        let ordinary_dir = build_dir.join(".ordinary");
        let extension_hidden_dir = ordinary_dir.join(name);
        create_dir_all(&extension_hidden_dir)?;

        if !should_build(&extension_hidden_dir, &extension_config, None, force)? {
            tracing::info!("no changes to config — using cached build");
            return Ok(());
        }

        generate(&extension_config, &extension_hidden_dir)?;

        if let Some(script) = &extension_config.build {
            let span = tracing::info_span!("script");

            span.in_scope(|| {
                ordinary_config::exec_script(&build_dir, &None, script)?;

                anyhow::Ok(())
            })?;
        }

        let component_bytes = if let Some(bin_path) = &extension_config.bin {
            fs_err::read(build_dir.join(bin_path))?
        } else {
            vec![]
        };

        tracing::info!(
            size.bin = %bytesize::ByteSize(component_bytes.len() as u64)
                .display()
                .si(),
            "compiled"
        );

        Ok(())
    })
}

pub fn generate(
    extension_config: &HostExtensionConfig,
    extension_hidden_dir: &Path,
) -> Result<(), Error> {
    if let Some(bingen_lang) = &extension_config.bindgen {
        match bingen_lang {
            Bindgen::V1Rust => {
                let span = tracing::info_span!("bindgen", mode = %bingen_lang);
                span.in_scope(|| {
                    let RustBindgenResult {
                        extension_wit,
                        guest_rs,
                        guest_wit,
                        bridge_rs,
                        bridge_wit,
                        build_sh,
                    } = bindgen(extension_config)?;

                    let guest_dir = extension_hidden_dir.join("guest");
                    create_dir_all(&guest_dir)?;
                    let bridge_dir = extension_hidden_dir.join("bridge");
                    create_dir_all(&bridge_dir)?;

                    fs_err::write(guest_dir.join("guest.rs"), guest_rs.as_bytes())?;
                    fs_err::write(guest_dir.join("Cargo.toml"), GUEST_CARGO_TOML.as_bytes())?;

                    fs_err::write(bridge_dir.join("bridge.rs"), bridge_rs.as_bytes())?;
                    fs_err::write(bridge_dir.join("Cargo.toml"), BRIDGE_CARGO_TOML.as_bytes())?;

                    let wit_dir = extension_hidden_dir.join("wit");
                    let wit_deps_dir = wit_dir.join("deps");

                    create_dir_all(&wit_deps_dir)?;

                    let bridge_dir = wit_deps_dir.join("ordinary-bridge-1.0.0");
                    create_dir_all(&bridge_dir)?;
                    fs_err::write(bridge_dir.join("package.wit"), bridge_wit.as_bytes())?;

                    let guest_dir = wit_deps_dir.join("ordinary-guest-1.0.0");
                    create_dir_all(&guest_dir)?;
                    fs_err::write(guest_dir.join("package.wit"), guest_wit.as_bytes())?;

                    let host_dir = wit_deps_dir.join("ordinary-host-1.0.0");
                    create_dir_all(&host_dir)?;
                    fs_err::write(host_dir.join("package.wit"), EXTENSION_WIT.as_bytes())?;

                    fs_err::write(wit_dir.join("extension.wit"), extension_wit.as_bytes())?;

                    fs_err::write(extension_hidden_dir.join("build.sh"), build_sh.as_bytes())?;

                    anyhow::Ok(())
                })?;
            }
        }
    }
    Ok(())
}
