// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use anyhow::{Error, bail};
use fs_err::create_dir_all;
use ordinary_config::{
    Bindgen, FunctionConfig, HostExtensionConfig, LanguageToolchain, OrdinaryAppConfig,
};
use std::collections::BTreeMap;
use std::path::Path;

mod bindgen;
use crate::build::v1::bindgen::{
    BRIDGE_CARGO_TOML, BUILDER_CARGO_TOML, BUILDER_SRC_MAIN_RS, GUEST_CARGO_TOML,
    RUNTIME_CARGO_TOML, RustBindgenResult,
};
use bindgen::{HOST_WIT, bindgen};
use ordinary_build_utils::should_build;

#[allow(clippy::too_many_lines)]
pub fn build(
    function_config: &FunctionConfig,
    project_dir: &Path,
    force: bool,
    extensions: &BTreeMap<String, HostExtensionConfig>,
) -> anyhow::Result<()> {
    let project_dir = project_dir.to_owned();
    let app_config = OrdinaryAppConfig::get(&project_dir, None, false)?;

    let (mut function_config, build_dir) = if let Some(reference) = &function_config.r#ref {
        let reference_path = project_dir.join(reference);
        let Some(reference_dir) = reference_path.parent() else {
            bail!("no parent dir for reference on function '{reference}'");
        };

        let mut json_bytes = fs_err::read(&reference_path)?;
        let function_config: FunctionConfig = simd_json::from_slice(json_bytes.as_mut_slice())?;

        (function_config, reference_dir.to_owned())
    } else {
        (function_config.clone(), project_dir.clone())
    };

    function_config.load_bindgen();
    let name = function_config.name_validated().to_owned();

    let span = tracing::info_span!(
        "fn",
        %name,
    );

    span.in_scope(|| {
        let ordinary_dir = build_dir.join(".ordinary");
        let function_hidden_dir = ordinary_dir.join(name);
        create_dir_all(&function_hidden_dir)?;

        if !should_build(&function_hidden_dir, &function_config, None, force)? {
            tracing::info!("no changes to config — using cached build");
            return Ok(());
        }

        generate(
            &app_config,
            &function_config,
            &function_hidden_dir,
            extensions,
        )?;

        if let Some(script) = &function_config.build {
            let span = tracing::info_span!("script");

            span.in_scope(|| {
                ordinary_config::exec_script(&build_dir, &None, script)?;

                anyhow::Ok(())
            })?;
        }

        let component_bytes = if let Some(bin_path) = &function_config.bin {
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
    app_config: &OrdinaryAppConfig,
    function_config: &FunctionConfig,
    function_hidden_dir: &Path,
    extensions: &BTreeMap<String, HostExtensionConfig>,
) -> Result<(), Error> {
    if let Some(bingen_lang) = &function_config.bindgen {
        match bingen_lang {
            Bindgen::V1Rust => {
                let span = tracing::info_span!("bindgen", mode = %bingen_lang);
                span.in_scope(|| {
                    let RustBindgenResult {
                        function_wit,
                        guest_rs,
                        guest_wit,
                        bridge_rs,
                        bridge_wit,
                        build_sh,
                        runtime_rs,
                    } = bindgen(app_config, function_config, extensions)?;

                    let generate_lua = if let Some(tc) = &function_config.toolchain {
                        matches!(tc, LanguageToolchain::Lua)
                    } else {
                        false
                    };

                    let guest_dir = function_hidden_dir.join("guest");
                    create_dir_all(&guest_dir)?;
                    let bridge_dir = function_hidden_dir.join("bridge");
                    create_dir_all(&bridge_dir)?;

                    if generate_lua && let Some(runtime_rs) = runtime_rs {
                        let builder_dir = function_hidden_dir.join("builder");
                        let builder_src_dir = builder_dir.join("src");
                        create_dir_all(&builder_src_dir)?;

                        let runtime_dir = function_hidden_dir.join("runtime");
                        let runtime_src_dir = runtime_dir.join("src");
                        create_dir_all(&runtime_src_dir)?;

                        fs_err::write(
                            builder_src_dir.join("main.rs"),
                            BUILDER_SRC_MAIN_RS.as_bytes(),
                        )?;
                        fs_err::write(
                            builder_dir.join("Cargo.toml"),
                            BUILDER_CARGO_TOML.as_bytes(),
                        )?;

                        fs_err::write(runtime_src_dir.join("lib.rs"), runtime_rs.as_bytes())?;
                        fs_err::write(
                            runtime_dir.join("Cargo.toml"),
                            RUNTIME_CARGO_TOML.as_bytes(),
                        )?;
                    }

                    fs_err::write(guest_dir.join("guest.rs"), guest_rs.as_bytes())?;
                    fs_err::write(guest_dir.join("Cargo.toml"), GUEST_CARGO_TOML.as_bytes())?;

                    fs_err::write(bridge_dir.join("bridge.rs"), bridge_rs.as_bytes())?;
                    fs_err::write(bridge_dir.join("Cargo.toml"), BRIDGE_CARGO_TOML.as_bytes())?;

                    let wit_dir = function_hidden_dir.join("wit");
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
                    fs_err::write(host_dir.join("package.wit"), HOST_WIT.as_bytes())?;

                    fs_err::write(wit_dir.join("function.wit"), function_wit.as_bytes())?;

                    fs_err::write(function_hidden_dir.join("build.sh"), build_sh.as_bytes())?;

                    anyhow::Ok(())
                })?;
            }
        }
    }
    Ok(())
}
