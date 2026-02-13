// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::client::{OrdinaryApiClient, compress_zstd};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use ordinary_config::OrdinaryConfig;
use std::error::Error;
use std::fs::read_to_string;
use std::path::Path;

pub async fn update(
    api_client: &OrdinaryApiClient<'_>,
    proj_path: &str,
) -> Result<(), Box<dyn Error>> {
    let path = Path::new(proj_path).join("ordinary.json");
    let config_json = read_to_string(path)?;

    let config: OrdinaryConfig = serde_json::from_str(&config_json)?;

    if let Some(content) = config.content {
        let content_path = Path::new(proj_path).join(content.file_path);
        let content_json = read_to_string(content_path)?;

        // todo: do validations down here too, to limit the work the server has to do

        let access_token = api_client.get_access(None).await?;

        tracing::info!("updating content on API server...");
        api_client
            .client
            .put(format!("{}/v1/content", api_client.addr))
            .body(compress_zstd(content_json.as_bytes())?)
            .query(&[("d", config.domain)])
            .header("Content-Encoding", "zstd")
            .header("Content-Type", "application/json")
            .header(
                "Authorization",
                format!("Bearer {}", b64.encode(&access_token)),
            )
            .send()
            .await?
            .bytes()
            .await?;
    }

    tracing::info!("content updated.");

    Ok(())
}
