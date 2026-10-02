// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::HostInfo;
use crate::client::OrdinaryHostClient;
use anyhow::bail;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use uuid::Uuid;

pub async fn metrics(
    host_client: &OrdinaryHostClient<'_>,
    correlation_id: Option<String>,
    service: String,
) -> anyhow::Result<String> {
    let correlation_id = correlation_id.unwrap_or(
        host_client
            .correlation_id
            .unwrap_or(Uuid::new_v4())
            .to_string(),
    );

    let access_token = host_client
        .host_get_access(None, Some(correlation_id.clone()))
        .await?;

    let metrics_req = host_client
        .client
        .get(format!("{}/v1/metrics/{}", host_client.addr, service))
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(&access_token)),
        )
        .header("x-correlation-id", correlation_id.clone());

    let metrics_res = metrics_req.send().await?;
    tracing::info!("fetched");

    Ok(metrics_res.text().await?)
}

pub async fn info(
    host_client: &OrdinaryHostClient<'_>,
    correlation_id: Option<String>,
) -> anyhow::Result<HostInfo> {
    let correlation_id = correlation_id.unwrap_or(
        host_client
            .correlation_id
            .unwrap_or(Uuid::new_v4())
            .to_string(),
    );

    let access_token = host_client
        .host_get_access(None, Some(correlation_id.clone()))
        .await?;

    let info_req = host_client
        .client
        .get(format!("{}/v1/info", host_client.addr))
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(&access_token)),
        )
        .header("x-correlation-id", correlation_id.clone());

    let info_res = info_req.send().await?;
    tracing::info!("fetched");

    Ok(info_res.json().await?)
}

pub async fn set_lock(
    host_client: &OrdinaryHostClient<'_>,
    correlation_id: Option<String>,
    account: &str,
    lock: bool,
) -> anyhow::Result<()> {
    let correlation_id = correlation_id.unwrap_or(
        host_client
            .correlation_id
            .unwrap_or(Uuid::new_v4())
            .to_string(),
    );

    let access_token = host_client
        .host_get_access(None, Some(correlation_id.clone()))
        .await?;

    vec![("a", account)];

    let lock_req = host_client
        .client
        .post(if lock {
            format!("{}/v1/moderation/lock", host_client.addr)
        } else {
            format!("{}/v1/moderation/unlock", host_client.addr)
        })
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(&access_token)),
        )
        .header("x-correlation-id", correlation_id.clone());

    let lock_res = lock_req.send().await?;

    if lock_res.status().is_success() {
        tracing::info!("{}", if lock { "locked" } else { "unlocked" });
        Ok(())
    } else {
        tracing::error!(status = %lock_res.status());
        bail!("{:?}", lock_res.status());
    }
}
