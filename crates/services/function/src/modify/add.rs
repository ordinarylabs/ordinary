// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use super as modify;
use crate::build::v1::{build, generate};
use ordinary_config::{LanguageToolchain, ORDINARY_DIRNAME, OrdinaryAppConfig};
use std::env::home_dir;
use std::path::Path;
use tracing::instrument;

#[expect(clippy::missing_panics_doc)]
#[instrument(skip_all, fields(name = tracing::field::display(name), toolchain = tracing::field::display(toolchain)), err)]
pub fn add(proj_path: &Path, name: &str, toolchain: &LanguageToolchain) -> anyhow::Result<()> {
    let (function_config, ref_config, function_dir, function_hidden_dir) =
        OrdinaryAppConfig::add_fn(proj_path, name, toolchain)?;

    let app_config_read = OrdinaryAppConfig::get(proj_path, None, true)?;
    app_config_read.validate(None)?;

    let extensions = app_config_read.host_extensions(
        home_dir()
            .expect("home dir doesn't exist")
            .join(ORDINARY_DIRNAME),
    );

    generate(
        &app_config_read,
        &function_config,
        &function_hidden_dir,
        &extensions,
    )?;
    modify::generate_component(name, toolchain, &function_dir)?;

    build(&ref_config, proj_path, true, &extensions)?;

    Ok(())
}
