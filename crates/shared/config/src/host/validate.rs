// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use super::OrdinaryHostConfig;
use crate::{DOMAIN_REGEX, STANDARD_HTTP_PORT, STANDARD_HTTPS_PORT};
use anyhow::bail;

#[allow(clippy::too_many_lines, clippy::similar_names)]
pub fn validate(config: &OrdinaryHostConfig) -> anyhow::Result<()> {
    let http_port = config.http_port.unwrap_or(STANDARD_HTTP_PORT);
    let https_port = config.https_port.unwrap_or(STANDARD_HTTPS_PORT);

    if https_port == http_port {
        bail!("http_port and https_port cannot be same value {https_port}");
    }

    if !DOMAIN_REGEX.is_match(&config.domain) {
        bail!("'domain' field is not a valid domain name");
    }

    if let Some(oidc_providers) = &config.oidc {
        for provider in oidc_providers {
            let provider_name = provider.provider();

            if !DOMAIN_REGEX.is_match(provider_name) {
                bail!("provider '{provider_name}' must be a valid domain name");
            }

            // todo: validate that `svg_icon` is only an SVG
        }
    }

    Ok(())
}
