// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use super as modify;
use crate::build::v1::{build, generate};
use anyhow::bail;
use ordinary_config::extension::ExtensionOperation;
use ordinary_config::{
    Bindgen, HostExtensionConfig, LanguageToolchain, ORDINARY_DIRNAME, OrdinaryHostConfig,
};
use ordinary_types::Kind;
use std::collections::BTreeMap;
use std::path::Path;
use tracing::instrument;

#[expect(clippy::similar_names)]
#[instrument(skip_all, fields(name = tracing::field::display(name), toolchain = tracing::field::display(toolchain)), err)]
pub fn add(proj_path: &Path, name: &str, toolchain: &LanguageToolchain) -> anyhow::Result<()> {
    let host_config_read = OrdinaryHostConfig::get(proj_path, true)?;
    host_config_read.validate()?;

    host_config_read.check_extension_name_exists(name)?;

    let extensions_dir = proj_path.join("extensions");
    let extension_dir = extensions_dir.join(name);
    let extension_hidden_dir = extension_dir.join(ORDINARY_DIRNAME).join(name);

    let extension_json_path = extension_dir.join("extension.json");

    if extension_dir.exists() || extension_json_path.exists() {
        bail!("extension already exists");
    }

    fs_err::create_dir_all(&extension_hidden_dir)?;

    let mut ops = BTreeMap::new();

    ops.insert(
        "echo".to_string(),
        ExtensionOperation {
            id: 0,
            input: Kind::String,
            output: Kind::String,
            ..Default::default()
        },
    );

    let extension_config = HostExtensionConfig {
        bindgen: Some(Bindgen::V1Rust),
        toolchain: Some(toolchain.clone()),
        name: Some(name.to_owned()),
        ops: Some(ops),
        ..Default::default()
    };

    let extension_json = serde_json::to_string_pretty(&extension_config)?;
    fs_err::write(extension_json_path, extension_json.as_bytes())?;

    let ref_config = HostExtensionConfig {
        r#ref: Some(format!("extensions/{name}/extension.json")),
        ..Default::default()
    };

    let mut host_config_write = OrdinaryHostConfig::get(proj_path, false)?;
    host_config_write.extensions.push(ref_config.clone());

    host_config_write.write(proj_path)?;

    generate(&extension_config, &extension_hidden_dir)?;
    modify::generate_component(name, toolchain, &extension_dir)?;

    build(&ref_config, proj_path, true)?;

    Ok(())
}
