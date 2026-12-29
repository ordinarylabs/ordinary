#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![expect(clippy::missing_errors_doc)]

// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

pub mod app;
pub mod host;

use ordinary_config::OrdinaryAppConfig;
use tracing::instrument;

#[instrument(err)]
pub fn add_model(path: &str, name: &str, uuid: Option<&str>) -> anyhow::Result<()> {
    OrdinaryAppConfig::add_model(path, name, uuid)
}
