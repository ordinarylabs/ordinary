// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

pub mod extension;
pub mod limits;
mod oidc;
mod validate;

use crate::extension::native::NATIVE_HTTP_CONFIG;
pub use crate::extension::{ExtensionAccessPermission, ExtensionOperation, HostExtensionConfig};
use crate::{LoggingConfig, MetricsConfig, NATIVE_REGISTRY, Secret, TlsConfig, TlsSource};
use anyhow::bail;
use hashbrown::HashMap;
pub use limits::*;
pub use oidc::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tracing::instrument;
use url::Url;
use validate::validate;

fn default_true() -> bool {
    true
}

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
    pub contacts: Option<Vec<String>>, // todo: move under `tls.LetsEncrypt`

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub tls: Option<TlsConfig>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub logging: Option<LoggingConfig>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub metrics: Option<MetricsConfig>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub http_port: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub https_port: Option<u16>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub oidc: Option<Vec<OidcProvider>>,

    #[serde(skip)]
    pub internal_oidc_map: Option<HashMap<String, OidcProvider>>,

    /// whether to serve the web console
    #[serde(default = "default_true")]
    pub console: bool,
    /// link to the location where you are able to obtain an invite token
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub invite_token_link: Option<String>,
    /// Secrets that can be used by OIDC or extensions.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub secrets: Option<BTreeMap<String, Secret>>,
    /// configuration for extensions
    #[serde(default)]
    pub extensions: Vec<HostExtensionConfig>,
    /// limits for applications running on the host
    #[serde(default)]
    pub limits: OrdinaryHostLimits,
}

impl OrdinaryHostConfig {
    /// gets ordinaryd.json from project path and deserializes struct
    pub fn get(proj_path: impl AsRef<Path>, load_refs: bool) -> anyhow::Result<OrdinaryHostConfig> {
        let path = proj_path.as_ref().join(crate::HOST_CONFIG_FILENAME);
        // todo: switch to async
        let mut config_json = fs_err::read(&path)?;

        let mut config = match simd_json::from_slice::<OrdinaryHostConfig>(&mut config_json) {
            Ok(config) => config,
            Err(err) => bail!("{}: {err}", path.display()),
        };

        config.load_oidc_map()?;

        if load_refs {
            config.load_refs(proj_path.as_ref())?;
        }

        Ok(config)
    }

    /// check that all configuration values are internally consistent
    /// and no non-existent properties or fields are used.
    #[instrument(skip_all, err, level = "debug")]
    pub fn validate(&self) -> anyhow::Result<()> {
        validate(self)
    }

    #[must_use]
    pub fn domain(&self) -> Option<&str> {
        (!self.domain.is_empty()).then_some(self.domain.as_str())
    }

    /// `contacts` emails prefixed with "mailto:"
    #[must_use]
    pub fn acme_contacts(&self) -> Vec<String> {
        self.contacts
            .as_ref()
            .unwrap_or(&vec![])
            .iter()
            .map(|c| format!("mailto:{c}"))
            .collect::<Vec<String>>()
    }

    /// `(key_path, cert_path)`
    #[must_use]
    pub fn tls_key_and_cert_paths(&self) -> Option<(PathBuf, PathBuf)> {
        if let Some(tls) = &self.tls
            && let TlsSource::FileSystem {
                key_path,
                cert_path,
            } = &tls.source
        {
            return Some((
                Path::new(key_path).to_path_buf(),
                Path::new(cert_path).to_path_buf(),
            ));
        }

        None
    }

    /// `directory`
    #[must_use]
    pub fn tls_acme_directory(&self) -> Option<Url> {
        if let Some(tls) = &self.tls
            && let TlsSource::Acme { directory, .. } = &tls.source
        {
            return Some(directory.to_url());
        }

        None
    }

    fn load_oidc_map(&mut self) -> anyhow::Result<()> {
        if let Some(oidc_providers) = self.oidc.as_mut() {
            let mut map = HashMap::new();

            for provider in oidc_providers {
                provider.load_issuer_url()?;

                let key = provider.provider();

                if map.contains_key(key) {
                    tracing::warn!(provider = %key, "multiple OIDC configurations with the same 'provider' value will result in a \"last writer wins\" scenario");
                }

                map.insert(key.clone(), provider.clone());
            }

            self.internal_oidc_map = Some(map);
        }

        Ok(())
    }

    #[must_use]
    pub fn oidc_provider(&self, provider: &str) -> Option<&OidcProvider> {
        if let Some(map) = &self.internal_oidc_map {
            map.get(provider)
        } else {
            None
        }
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

                if let Some(apps) = &base_extension_config.apps {
                    ref_function_config.apps = Some(apps.clone());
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

        if !proj_path.exists() {
            std::fs::create_dir_all(proj_path)?;
        }

        let ordinaryd_json = serde_json::to_string_pretty(self)?;

        let mut file = fs_err::File::create(proj_path.join(crate::HOST_CONFIG_FILENAME))?;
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
