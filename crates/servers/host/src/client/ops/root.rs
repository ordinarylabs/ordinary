// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::client::OrdinaryHostClient;
use anyhow::bail;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use hyper::header;
use ordinary_server_utils::X_CORRELATION_ID;
use uuid::Uuid;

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

    let lock_req = host_client
        .client
        .post(if lock {
            format!("{}/v1/moderation/lock", host_client.addr)
        } else {
            format!("{}/v1/moderation/unlock", host_client.addr)
        })
        .query(&[("account", account)])
        .header(
            header::AUTHORIZATION,
            format!("Bearer {}", b64.encode(&access_token)),
        )
        .header(X_CORRELATION_ID, correlation_id.clone());

    let lock_res = lock_req.send().await?;

    if lock_res.status().is_success() {
        tracing::info!("{}", if lock { "locked" } else { "unlocked" });
        Ok(())
    } else {
        tracing::error!(status = %lock_res.status());
        bail!("{:?}", lock_res.status());
    }
}
