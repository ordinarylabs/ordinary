#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::missing_errors_doc, clippy::cast_precision_loss)]

// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use base64::{Engine as B64Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use std::path::Path;

pub mod csp;
pub mod css;
pub mod r#gen;
pub mod html;
pub mod js;

fn hash_to_b64(hash: &blake3::Hash) -> Vec<u8> {
    b64.encode(hash.as_bytes()).into_bytes()
}

pub fn should_build<T>(
    dir: &Path,
    config: &T,
    additional: Option<&[u8]>,
    force: bool,
) -> anyhow::Result<bool>
where
    T: serde::Serialize,
{
    let mut should_build = force;

    // todo: include configs for dependencies (i.e globals, content, models)
    let config_string = simd_json::to_string(config)?;
    let config_checksum = blake3::hash(config_string.as_bytes());
    let config_checksum = hash_to_b64(&config_checksum);
    let config_checksum_path = dir.join("config.checksum");

    if config_checksum_path.exists() {
        let prev_checksum = fs_err::read(&config_checksum_path)?;

        if prev_checksum != config_checksum {
            fs_err::write(config_checksum_path, config_checksum)?;

            tracing::info!("config has changed — rebuilding");
            should_build = true;
        }
    } else {
        fs_err::write(config_checksum_path, config_checksum)?;
        should_build = true;
    }

    if let Some(additional) = additional {
        let additional_checksum = blake3::hash(additional);
        let additional_checksum = hash_to_b64(&additional_checksum);
        let additional_checksum_path = dir.join("additional.checksum");

        if additional_checksum_path.exists() {
            let prev_checksum = fs_err::read(&additional_checksum_path)?;

            if prev_checksum != additional_checksum {
                tracing::info!("additional has changed — rebuilding");

                fs_err::write(additional_checksum_path, additional_checksum)?;
                should_build = true;
            }
        } else {
            fs_err::write(additional_checksum_path, additional_checksum)?;
            should_build = true;
        }
    }

    Ok(should_build)
}
