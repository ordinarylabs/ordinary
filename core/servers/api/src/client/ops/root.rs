// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::ApiInfo;
use crate::client::OrdinaryApiClient;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use uuid::Uuid;

pub async fn info(
    api_client: &OrdinaryApiClient<'_>,
    correlation_id: Option<String>,
) -> anyhow::Result<ApiInfo> {
    let correlation_id = correlation_id.unwrap_or(
        api_client
            .correlation_id
            .unwrap_or(Uuid::new_v4())
            .to_string(),
    );

    let access_token = api_client
        .get_access(None, Some(correlation_id.clone()))
        .await?;

    let metadata_req = api_client
        .client
        .get(format!("{}/v1/info", api_client.addr))
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(&access_token)),
        )
        .header("x-correlation-id", correlation_id.clone());

    let metadata_res = metadata_req.send().await?;
    tracing::info!("fetched");

    Ok(metadata_res.json().await?)
}
