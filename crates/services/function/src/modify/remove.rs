// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use ordinary_config::OrdinaryAppConfig;
use std::path::Path;
use tracing::instrument;

#[instrument(skip_all, fields(name = tracing::field::display(name)), err)]
pub fn remove(proj_path: &Path, name: &str) -> anyhow::Result<()> {
    OrdinaryAppConfig::remove_fn(proj_path, name)
}
