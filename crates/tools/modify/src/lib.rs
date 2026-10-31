#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::missing_errors_doc)]

// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

pub mod app;
pub mod host;

use anyhow::bail;
use ordinary_config::{APP_CONFIG_FILENAME, DatabaseModelConfig, OrdinaryAppConfig, UuidVersion};
use std::{io::Write, path::Path};
use tracing::instrument;

#[instrument(err)]
pub fn add_model(path: &str, name: &str, uuid: Option<&str>) -> anyhow::Result<()> {
    let proj_path = Path::new(path);
    let mut app_config = OrdinaryAppConfig::get(path, None, false)?;

    let mut database_config = app_config.database.unwrap_or_default();

    if database_config.models.len() < 255 {
        let next_idx = database_config.models.len();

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

        let ordinary_json = serde_json::to_string_pretty(&app_config)?;

        let mut file = fs_err::File::create(proj_path.join(APP_CONFIG_FILENAME))?;
        file.write_all(ordinary_json.as_bytes())?;
    } else {
        tracing::error!("cannot support more than 255 models for a single project.");
    }

    Ok(())
}
