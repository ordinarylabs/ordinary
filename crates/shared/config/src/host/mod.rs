// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

pub mod extension;
pub mod limits;

use crate::extension::native::NATIVE_HTTP_CONFIG;
pub use crate::extension::{ExtensionAccessPermission, ExtensionOperation, HostExtensionConfig};
use crate::{LoggingConfig, NATIVE_REGISTRY};
use anyhow::bail;
pub use limits::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

/// Config definition for an Ordinary API Instance
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Clone, Default, Debug)]
pub struct OrdinaryHostConfig {
    /// domain name the `ordinaryd` instance will use.
    ///
    /// i.e `api.example.com`.
    pub domain: String,
    /// contacts used for Let's Encrypt certs
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub contacts: Option<Vec<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub logging: Option<LoggingConfig>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub http_port: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub https_port: Option<u16>,

    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[serde(default)]
    pub proxied_metrics: Vec<ProxiedMetric>,
    /// whether to serve the web console
    #[serde(default)]
    pub console: bool,
    /// link to the location where you are able to obtain an invite token
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub invite_token_link: Option<String>,
    /// configuration for extensions
    #[serde(default)]
    pub extensions: Vec<HostExtensionConfig>,
    /// limits for applications running on the host
    #[serde(default)]
    pub limits: OrdinaryHostLimits,
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct ProxiedMetric {
    pub name: String,
    pub endpoint: String,
}

impl OrdinaryHostConfig {
    /// gets ordinaryd.json from project path and deserializes struct
    pub fn get(proj_path: impl AsRef<Path>, load_refs: bool) -> anyhow::Result<OrdinaryHostConfig> {
        let path = proj_path.as_ref().join("ordinaryd.json");
        // todo: switch to async
        let mut config_json = fs::read(&path)?;

        let mut config = match simd_json::from_slice::<OrdinaryHostConfig>(&mut config_json) {
            Ok(config) => config,
            Err(err) => bail!("{}: {err}", path.display()),
        };

        if load_refs {
            config.load_refs(proj_path.as_ref())?;
        }

        Ok(config)
    }

    #[must_use]
    pub fn domain(&self) -> Option<&str> {
        (!self.domain.is_empty()).then_some(self.domain.as_str())
    }

    fn load_refs(&mut self, proj_path: &Path) -> anyhow::Result<()> {
        Self::load_extension_refs(proj_path, &mut self.extensions)?;

        Ok(())
    }

    fn load_extension_refs(
        proj_path: &Path,
        extension_configs: &mut Vec<HostExtensionConfig>,
    ) -> anyhow::Result<()> {
        for base_extension_config in extension_configs {
            if let Some(registry) = &base_extension_config.registry
                && registry == NATIVE_REGISTRY
                && let Some(name) = &base_extension_config.name
            {
                match name.as_str() {
                    "http" => base_extension_config
                        .ops
                        .clone_from(&NATIVE_HTTP_CONFIG.ops),
                    _ => {
                        tracing::warn!("unknown native extension '{name}'");
                    }
                }
            }

            if let Some(reference) = &base_extension_config.r#ref {
                let json_path = proj_path.join(reference);
                let mut json_bytes = fs_err::read(json_path)?;

                let mut ref_function_config: HostExtensionConfig =
                    simd_json::from_slice(json_bytes.as_mut_slice())?;
                ref_function_config.load_bindgen();

                ref_function_config
                    .r#ref
                    .clone_from(&base_extension_config.r#ref);

                if let Some(name) = &base_extension_config.name {
                    ref_function_config.name = Some(name.clone());
                }

                *base_extension_config = ref_function_config;
            } else {
                base_extension_config.load_bindgen();
            }
        }

        Ok(())
    }

    pub fn write(&self, proj_path: &Path) -> anyhow::Result<()> {
        use std::io::Write;

        let ordinaryd_json = serde_json::to_string_pretty(self)?;

        let mut file = fs::File::create(proj_path.join("ordinaryd.json"))?;
        file.write_all(ordinaryd_json.as_bytes())?;

        Ok(())
    }

    pub fn check_extension_name_exists(&self, name: &str) -> anyhow::Result<()> {
        for extension_config in &self.extensions {
            if extension_config.name.as_deref() == Some(name) {
                bail!("extension with name {name} already exists");
            }
        }

        Ok(())
    }
}
