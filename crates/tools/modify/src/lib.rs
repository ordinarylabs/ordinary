#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![expect(clippy::missing_errors_doc)]

// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

pub mod app;
pub mod host;

use anyhow::bail;
use ordinary_config::{DatabaseModelConfig, OrdinaryAppConfig, UuidVersion};
use std::path::Path;
use tracing::instrument;

#[instrument(err)]
pub fn add_model(path: &str, name: &str, uuid: Option<&str>) -> anyhow::Result<()> {
    let proj_path = Path::new(path);
    let mut app_config = OrdinaryAppConfig::get(path, None, false)?;

    let mut database_config = app_config.database.unwrap_or_default();

    let next_idx = database_config.models.len();

    if next_idx > 256 {
        bail!("cannot support more than 256 models for a single database");
    }

    database_config.models.push(DatabaseModelConfig {
        idx: u8::try_from(next_idx)?,
        name: name.to_string(),
        fields: vec![],
        uuid: match uuid {
            Some(uuid) => match uuid {
                "v4" => Some(UuidVersion::V4),
                "v7" => Some(UuidVersion::V7),
                _ => bail!("invalid UUID version"),
            },
            None => None,
        },
    });

    app_config.database = Some(database_config);

    app_config.write(proj_path)?;

    Ok(())
}
