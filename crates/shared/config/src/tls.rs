// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::{LETS_ENCRYPT_PRODUCTION_DIRECTORY, LETS_ENCRYPT_STAGING_DIRECTORY};
use serde::{Deserialize, Serialize};
use url::Url;

pub const ALPN_ACME_TLS_1_STR: &str = "acme-tls/1";
pub const ALPN_ACME_TLS_1: &[u8] = ALPN_ACME_TLS_1_STR.as_bytes();
pub const ALPN_H2_STR: &str = "h2";
pub const ALPN_H2: &[u8] = ALPN_H2_STR.as_bytes();
pub const ALPN_HTTP_1_1_STR: &str = "http/1.1";
pub const ALPN_HTTP_1_1: &[u8] = ALPN_HTTP_1_1_STR.as_bytes();

#[inline]
#[must_use]
pub fn alpn_protocol_to_str(alpn_protocol: &[u8]) -> &'static str {
    match alpn_protocol {
        ALPN_ACME_TLS_1 => ALPN_ACME_TLS_1_STR,
        ALPN_HTTP_1_1 => ALPN_HTTP_1_1_STR,
        ALPN_H2 => ALPN_H2_STR,
        _ => "unknown",
    }
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct TlsConfig {
    pub source: TlsSource,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    /// full list of ALPN protocol IDs: <https://www.iana.org/assignments/tls-extensiontype-values#alpn-protocol-ids>
    ///
    /// not all are currently implemented, but can be added if an issue is opened: <https://codeberg.org/ordinarylabs/Ordinary/issues>
    protocols: Option<Vec<TlsAlpn>>,
}

impl TlsConfig {
    #[must_use]
    pub fn protocols(&self) -> Vec<TlsAlpn> {
        self.protocols.clone().unwrap_or_default()
    }
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Clone, Debug)]
pub enum TlsSource {
    Acme {
        directory: TlsAcmeDirectory,
        challenge: TlsAcmeChallenge,
    },
    Secrets {
        key_name: String,
        cert_name: String,
    },
    FileSystem {
        key_path: String,
        cert_path: String,
    },
    SelfSigned,
}

impl Default for TlsSource {
    fn default() -> Self {
        Self::Acme {
            directory: TlsAcmeDirectory::default(),
            challenge: TlsAcmeChallenge::default(),
        }
    }
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub enum TlsAcmeDirectory {
    Url(Url),
    LetsEncrypt,
    #[default]
    LetsEncryptStaging,
}

impl TlsAcmeDirectory {
    /// ## Panics
    ///
    /// can panic if `LETS_ENCRYPT_PRODUCTION_DIRECTORY` or `LETS_ENCRYPT_STAGING_DIRECTORY`
    /// fail to parse as URLs. this should never happen as they are both valid URLs.
    #[must_use]
    pub fn to_url(&self) -> Url {
        match self {
            Self::Url(url) => url.clone(),
            Self::LetsEncrypt => LETS_ENCRYPT_PRODUCTION_DIRECTORY
                .parse()
                .expect("Let's Encrypt production URL failed to parse"),
            Self::LetsEncryptStaging => LETS_ENCRYPT_STAGING_DIRECTORY
                .parse()
                .expect("Let's Encrypt staging URL failed to parse"),
        }
    }
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub enum TlsAcmeChallenge {
    #[default]
    /// <https://letsencrypt.org/docs/challenge-types/#tls-alpn-01>
    TlsAlpn01,
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Clone, Debug)]
pub enum TlsAlpn {
    #[serde(rename = "h2")]
    H2,
    #[serde(rename = "http/1.1")]
    Http11,
}

impl TlsAlpn {
    #[must_use]
    pub fn to_bytes(&self) -> &'static [u8] {
        match self {
            Self::H2 => ALPN_H2,
            Self::Http11 => ALPN_HTTP_1_1,
        }
    }
}
