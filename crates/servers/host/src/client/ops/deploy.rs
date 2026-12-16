// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::client::{OrdinaryHostClient, compress_zstd};
use anyhow::bail;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use hyper::header;
use ordinary_config::OrdinaryHostConfig;
use ordinary_server_utils::X_CORRELATION_ID;
use uuid::Uuid;

fn set_contacts(host_config: &mut OrdinaryHostConfig) -> anyhow::Result<()> {
    if host_config.contacts.is_none() || host_config.contacts.as_ref().is_some_and(Vec::is_empty) {
        if let Ok(contacts) = std::env::var("ORDINARYD_CONTACTS") {
            host_config.contacts = Some(
                contacts
                    .split(',')
                    .map(ToString::to_string)
                    .collect::<Vec<String>>(),
            );
        } else {
            bail!(
                r#""contacts" array is empty in `ordinaryd.json` and no `ORDINARYD_CONTACTS` environment variable is present.
add email address(es) to "contacts" array or [comma delimited] to `ORDINARYD_CONTACTS` (e.g. ORDINARYD_CONTACTS=qwer@example.com,asdf@example.com)."#
            );
        }
    }

    Ok(())
}

pub async fn deploy(host_client: &OrdinaryHostClient<'_>, proj_path: &str) -> anyhow::Result<()> {
    let correlation_id = host_client
        .correlation_id
        .unwrap_or(Uuid::new_v4())
        .to_string();

    let mut config = OrdinaryHostConfig::get(proj_path, true)?;
    config.validate()?;
    set_contacts(&mut config)?;

    let access_token = host_client
        .host_get_access(None, Some(correlation_id.clone()))
        .await?;

    tracing::info!("deploying host...");

    let res = host_client
        .client
        .put(format!("{}/v1/deploy", host_client.addr))
        .body(compress_zstd(serde_json::to_string(&config)?.as_bytes())?)
        .header(X_CORRELATION_ID, correlation_id)
        .header(header::CONTENT_ENCODING, "zstd")
        .header(
            header::AUTHORIZATION,
            format!("Bearer {}", b64.encode(access_token)),
        )
        .header(header::CONTENT_TYPE, mime::APPLICATION_JSON.as_ref())
        .send()
        .await?;

    let status = res.status();

    if !status.is_success() {
        let res = res.bytes().await?;

        if !res.is_empty() {
            let message = std::str::from_utf8(&res)?;
            bail!("operation failed. status: {status}, message: {message}")
        }

        bail!("operation failed. status: {status}");
    }

    Ok(())
}
