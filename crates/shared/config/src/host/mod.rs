// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

pub mod extension;
pub mod limits;
mod validate;

use crate::extension::native::NATIVE_HTTP_CONFIG;
pub use crate::extension::{ExtensionAccessPermission, ExtensionOperation, HostExtensionConfig};
use crate::{LoggingConfig, NATIVE_REGISTRY, Secret};
use anyhow::bail;
use hashbrown::HashMap;
pub use limits::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use tracing::instrument;
use url::Url;
use validate::validate;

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

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub oidc: Option<Vec<OidcProvider>>,

    #[serde(skip)]
    pub internal_oidc_map: Option<HashMap<String, OidcProvider>>,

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

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Clone, Debug)]
pub enum OidcProvider {
    Custom {
        /// should be the provider's domain name. must be unique across
        /// providers (if there are multiple).
        provider: String,
        /// display name (what will be shown on a button)
        display: String,

        /// SVG icon that represents the linked provider
        #[serde(skip_serializing_if = "Option::is_none")]
        #[serde(default)]
        svg_icon: Option<String>,

        /// the issuer URL supplied by your OIDC/OAuth provider
        issuer_url: Url,

        #[serde(skip)]
        stripped_issuer_url: Option<String>,

        /// the client ID supplied for your service by your OIDC/OAuth provider
        client_id: String,
        /// references which host secret to use for this provider's `client_secret`
        #[serde(skip_serializing_if = "Option::is_none")]
        #[serde(default)]
        client_secret: Option<String>,

        /// will set the redirect URL to use `http(s)://127.0.0.1:{http_port|https_port}/oidc`
        /// instead of `http(s)://{domain}/oidc` (should mostly be useful for testing)
        use_port_for_redirect: bool,
    },
}

impl OidcProvider {
    #[must_use]
    pub fn provider(&self) -> &String {
        match self {
            Self::Custom { provider, .. } => provider,
        }
    }

    #[must_use]
    pub fn display(&self) -> &String {
        match self {
            Self::Custom { display, .. } => display,
        }
    }

    #[must_use]
    pub fn icon(&self) -> &Option<String> {
        match self {
            Self::Custom { svg_icon, .. } => svg_icon,
        }
    }

    fn load_issuer_url(&mut self) -> anyhow::Result<()> {
        match self {
            Self::Custom {
                issuer_url,
                stripped_issuer_url,
                ..
            } => {
                let issuer_url_string = issuer_url.to_string();

                let valid_url_string = if let Some(stripped) =
                    issuer_url_string.strip_suffix("/.well-known/openid-configuration")
                {
                    Url::parse(stripped)?.to_string()
                } else {
                    issuer_url_string
                };

                if let Some(stripped_trailing_slash) = valid_url_string.strip_suffix("/") {
                    *stripped_issuer_url = Some(stripped_trailing_slash.to_string());
                } else {
                    *stripped_issuer_url = Some(valid_url_string);
                }
            }
        }

        Ok(())
    }

    #[must_use]
    pub fn issuer_url(&self) -> String {
        match self {
            Self::Custom {
                issuer_url,
                stripped_issuer_url,
                ..
            } => {
                if let Some(stripped) = stripped_issuer_url {
                    stripped.clone()
                } else {
                    issuer_url.to_string()
                }
            }
        }
    }

    #[must_use]
    pub fn client_id(&self) -> &String {
        match self {
            Self::Custom { client_id, .. } => client_id,
        }
    }

    #[must_use]
    pub fn client_secret(&self) -> Option<&String> {
        match self {
            Self::Custom { client_secret, .. } => client_secret.as_ref(),
        }
    }

    #[must_use]
    pub fn use_port_for_redirect(&self) -> bool {
        match self {
            Self::Custom {
                use_port_for_redirect,
                ..
            } => *use_port_for_redirect,
        }
    }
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
