// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

pub mod artifact;
pub mod assets;
pub mod auth;
pub mod cache;
pub mod function;
pub mod middleware;
pub mod model;
pub mod monitor;
pub mod proxy;
pub mod secrets;
pub mod storage;
mod tls;

pub use artifact::*;
pub use assets::*;
pub use auth::*;
pub use cache::*;
pub use function::*;
pub use middleware::*;
pub use model::*;
pub use monitor::*;
pub use proxy::*;
pub use secrets::*;
pub use storage::*;

use serde::{Deserialize, Serialize};

use crate::limits::tls::{Source, TlsLimits};
use crate::{MiddlewareMechanism, OrdinaryAppConfig, TlsConfig};
use anyhow::bail;
use hashbrown::HashSet;
use regex::Regex;

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub struct OrdinaryHostLimits {
    #[serde(default)]
    pub app_domains: Vec<String>,
    #[serde(default)]
    pub privileged_domains: Vec<String>,

    #[serde(default)]
    pub tls: TlsLimits,

    #[serde(default)]
    pub proxy: ProxyLimits,
    #[serde(default)]
    pub middleware: MiddlewareLimits,

    #[serde(default)]
    pub function: FunctionLimits,
    #[serde(default)]
    pub auth: AuthLimits,
    #[serde(default)]
    pub monitor: MonitorLimits,
    #[serde(default)]
    pub storage: StorageLimits,
}

#[expect(clippy::too_many_lines)]
pub fn check_config_against_limits(
    config: &OrdinaryAppConfig,
    host: Option<&str>,
    limits: &OrdinaryHostLimits,
    privileged_domains: &HashSet<String>,
) -> anyhow::Result<()> {
    let domain = config.domain(host)?;

    if let Some(tls_config) = config.tls(host) {
        check_app_tls_against_limits(limits, &tls_config)?;
    }

    if privileged_domains.contains(&domain) {
        return Ok(());
    }

    if let Some(canonical) = &config.internal_canonical {
        let mut is_valid = false;

        if canonical == &domain {
            is_valid = true;
        }

        if let Some(cnames) = &config.cnames(host) {
            for cname in cnames {
                if cname == canonical {
                    is_valid = true;
                    break;
                }
            }
        }

        if !is_valid {
            bail!("canonical: {canonical}, is not in 'domain' or 'cnames'");
        }
    }

    if let Some(http_config) = &config.http
        && let Some(proxies) = &http_config.proxies
    {
        if proxies.len() > limits.proxy.count as usize {
            bail!(
                "proxy count {} greater than limit {}",
                proxies.len(),
                limits.proxy.count
            );
        }

        let mut disallowed_target_regexes =
            Vec::with_capacity(limits.proxy.disallowed_targets.len());

        for disallowed in &limits.proxy.disallowed_targets {
            disallowed_target_regexes.push(Regex::new(disallowed)?);
        }

        for proxy in proxies {
            if let Some(tls_config) = &proxy.tls {
                check_app_tls_against_limits(limits, tls_config)?;
            }

            for re in &disallowed_target_regexes {
                if re.is_match(&proxy.target) {
                    bail!(
                        "proxy target {} is disallowed by rule {}",
                        proxy.target,
                        re.as_str()
                    )
                }
            }
        }
    }

    if let Some(http_config) = &config.http
        && let Some(middlewares) = &http_config.middlewares
    {
        if middlewares.len() > limits.middleware.count as usize {
            bail!(
                "middlewares count {} greater than limit {}",
                middlewares.len(),
                limits.middleware.count
            );
        }

        let mut disallowed_endpoint_regexes =
            Vec::with_capacity(limits.middleware.disallowed_endpoints.len());

        for disallowed in &limits.middleware.disallowed_endpoints {
            disallowed_endpoint_regexes.push(Regex::new(disallowed)?);
        }

        for middleware in middlewares {
            match &middleware.mechanism {
                MiddlewareMechanism::Request { endpoint } => {
                    for re in &disallowed_endpoint_regexes {
                        if re.is_match(endpoint) {
                            bail!(
                                "middleware endpoint {endpoint} is disallowed by rule {}",
                                re.as_str()
                            )
                        }
                    }
                }
            }
        }
    }

    if let Some(function_configs) = &config.functions {
        if function_configs.len() > limits.function.count as usize {
            bail!(
                "function count {} greater than limit {}",
                function_configs.len(),
                limits.function.count
            );
        }

        for function_config in function_configs {
            if let Some(timeout) = function_config.timeout
                && timeout > limits.function.max_timeout
            {
                bail!(
                    "function timeout {} greater than limit {} for {}",
                    timeout,
                    limits.function.max_timeout,
                    function_config.name_validated()
                );
            }
        }
    }

    if let Some(storage_size) = config.storage_size
        && storage_size > limits.storage.max_app_storage
    {
        bail!("storage size is greater than limit");
    }

    if let Some(database_config) = &config.database {
        if database_config.models.len() > limits.storage.database.max_model_definitions as usize {
            bail!(
                "model definition count {} greater than limit {}",
                database_config.models.len(),
                limits.storage.database.max_model_definitions
            );
        }

        for model in &database_config.models {
            if model.fields.len() > limits.storage.database.max_model_fields as usize {
                bail!(
                    "model field count {} greater than limit {} for {}",
                    model.fields.len(),
                    limits.storage.database.max_model_fields,
                    model.name,
                );
            }
        }
    }

    if let Some(secrets) = &config.secrets
        && secrets.len() > limits.storage.secrets.max_count as usize
    {
        bail!(
            "secrets len {} exceeds max count limit {}",
            secrets.len(),
            limits.storage.secrets.max_count
        );
    }

    Ok(())
}

fn check_app_tls_against_limits(
    limits: &OrdinaryHostLimits,
    tls_config: &TlsConfig,
) -> anyhow::Result<()> {
    match &tls_config.source {
        TlsSource::FileSystem { .. } => {
            if !limits.tls.source.contains(&Source::FileSystem) {
                bail!("cannot use the file system as a TLS cert/secret source");
            }
        }
        TlsSource::Secrets { .. } => {
            if !limits.tls.source.contains(&Source::Secrets) {
                bail!("cannot use the secret store as a TLS cert/secret source");
            }
        }
        TlsSource::Acme { .. } => {
            if !limits.tls.source.contains(&Source::Acme) {
                bail!("cannot use let's encrypt as a TLS cert/secret source");
            }
        }
        TlsSource::SelfSigned => {
            if !limits.tls.source.contains(&Source::SelfSigned) {
                bail!("cannot use let's encrypt as a TLS cert/secret source");
            }
        }
    }

    Ok(())
}
