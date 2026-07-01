#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::missing_errors_doc, clippy::cast_precision_loss)]

// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use ordinary_config::{OrdinaryConfig, TemplateConfig};

pub fn template_wit(
    _app_config: &OrdinaryConfig,
    _template_config: &TemplateConfig,
) -> anyhow::Result<String> {
    Ok(String::new())
}

pub fn template_translation_flexbuffer_vector(
    _app_config: &OrdinaryConfig,
    _template_config: &TemplateConfig,
) -> anyhow::Result<String> {
    Ok(String::new())
}
