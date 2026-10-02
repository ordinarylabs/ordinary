// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub struct AppExtensionConfig {
    /// overwrite name to handle collisions
    pub registry: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    /// name of the extension to be included from the host.
    pub name: Option<String>,
    /// list of ops the application will include from the extension.
    pub ops: Vec<String>,
}

impl AppExtensionConfig {
    #[must_use]
    pub fn name(&self, alias: String) -> String {
        self.name.clone().unwrap_or(alias)
    }
}
