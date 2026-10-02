// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use ordinary_config::OrdinaryAppConfig;
use std::path::Path;
use tracing::instrument;

#[allow(clippy::similar_names, clippy::missing_panics_doc)]
#[instrument(skip_all, fields(name = tracing::field::display(name)), err)]
pub fn remove(proj_path: &Path, name: &str) -> anyhow::Result<()> {
    let read_config = OrdinaryAppConfig::get(proj_path, None, true)?;
    read_config.validate(None)?;

    if let Some(function_configs) = read_config.functions {
        if let Some(function_config) = function_configs
            .iter()
            .find(|fc| fc.name_validated() == name)
        {
            if let Some(function_json) = &function_config.r#ref
                && let Some(parent) = Path::new(proj_path).join(function_json).parent()
            {
                fs_err::remove_dir_all(parent)?;

                let mut app_config_write = OrdinaryAppConfig::get(proj_path, None, false)?;

                if let Some(function_configs) = app_config_write.functions.as_mut() {
                    let new_function_configs = function_configs
                        .iter()
                        .filter(|fc| fc.r#ref.as_ref() != Some(function_json))
                        .cloned()
                        .collect::<Vec<_>>();

                    *function_configs = new_function_configs;
                }

                app_config_write.write(proj_path)?;
            }
        } else {
            tracing::warn!("no function with name '{name}'");
        }
    } else {
        tracing::warn!("no functions in this config");
    }

    Ok(())
}
