// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::TlsConfig;
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub struct TcpConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub proxies: Option<Vec<TcpProxy>>,
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub struct TcpProxy {
    /// custom domain with an ALIAS/CNAME pointing at the primary `OrdinaryAppConfig::domain`
    /// and a TXT record indicating ownership (i.e. `ordinary=your.config.domain`).
    ///
    /// i.e `example.com`
    pub domain: String,

    /// preferred port that the proxy will listen on in a `--dedicated-ports`
    /// configured multi-tenant server OR a standalone app instance.
    ///
    /// i.e `8080`
    pub port: u16,

    /// addr for resource to proxy.
    ///
    /// i.e. `http://127.0.0.1:8080`
    pub target: String,

    /// TLS config for the proxy
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub tls: Option<TlsConfig>,
}
