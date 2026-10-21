// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use serde::{Deserialize, Serialize};
use url::Url;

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

    pub(super) fn load_issuer_url(&mut self) -> anyhow::Result<()> {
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
