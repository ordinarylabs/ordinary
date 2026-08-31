// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use super as modify;
use crate::build::v1::{build, generate};
use anyhow::bail;
use ordinary_config::{Bindgen, FunctionConfig, FunctionToolchain, OrdinaryConfig};
use ordinary_types::Kind;
use std::path::Path;
use tracing::instrument;

#[allow(clippy::similar_names)]
#[instrument(skip_all, fields(name = tracing::field::display(name), toolchain = tracing::field::display(toolchain)), err)]
pub fn add(proj_path: &Path, name: &str, toolchain: &FunctionToolchain) -> anyhow::Result<()> {
    let app_config_read = OrdinaryConfig::get(proj_path, true)?;
    app_config_read.validate()?;
    app_config_read.check_function_name_exists(name)?;

    let functions_dir = proj_path.join("functions");
    let function_dir = functions_dir.join(name);
    let function_hidden_dir = function_dir.join(".ordinary").join(name);

    let function_json_path = function_dir.join("function.json");

    if function_dir.exists() || function_json_path.exists() {
        bail!("function already exists");
    }

    fs_err::create_dir_all(&function_hidden_dir)?;

    let function_config = FunctionConfig {
        bindgen: Some(Bindgen::V1Rust),
        toolchain: Some(toolchain.clone()),
        name: Some(name.to_owned()),
        readonly: Some(true),
        input: Some(Kind::String),
        output: Some(Kind::String),
        ..Default::default()
    };

    let function_json = serde_json::to_string_pretty(&function_config)?;
    fs_err::write(function_json_path, function_json.as_bytes())?;

    let ref_config = FunctionConfig {
        r#ref: Some(format!("functions/{name}/function.json")),
        ..Default::default()
    };

    let mut app_config_write = OrdinaryConfig::get(proj_path, false)?;

    if let Some(function_configs) = app_config_write.functions.as_mut() {
        function_configs.push(ref_config.clone());
    } else {
        app_config_write.functions = Some(vec![ref_config.clone()]);
    }

    app_config_write.write(proj_path)?;

    let app_config_read = OrdinaryConfig::get(proj_path, true)?;
    app_config_read.validate()?;

    generate(&app_config_read, &function_config, &function_hidden_dir)?;
    modify::generate_component(name, toolchain, &function_dir)?;

    build(&ref_config, proj_path, true)?;

    Ok(())
}
