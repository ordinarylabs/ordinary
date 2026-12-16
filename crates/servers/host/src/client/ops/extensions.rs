// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::client::{OrdinaryHostClient, compress_zstd};
use anyhow::bail;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use hyper::header;
use ordinary_config::{FfiVersion, HostExtensionConfig, OrdinaryHostConfig};
use ordinary_server_utils::X_CORRELATION_ID;
use std::path::Path;

pub async fn upload(
    host_client: &OrdinaryHostClient<'_>,
    proj_path: &str,
    extension_name: &str,
) -> anyhow::Result<()> {
    let config = OrdinaryHostConfig::get(proj_path, true)?;
    config.validate()?;

    let correlation_id = host_client
        .correlation_id
        .unwrap_or(uuid::Uuid::new_v4())
        .to_string();

    if let Some(extension_config) = config
        .extensions
        .iter()
        .find(|e| e.name_validated() == extension_name)
    {
        let access_token = host_client
            .host_get_access(None, Some(correlation_id.clone()))
            .await?;

        let extension_bytes = get_extension_bin(proj_path, extension_config)?;

        tracing::info!(
            nm = %extension_config.name_validated(),
            "uploading...",
        );

        host_client
            .client
            .put(format!("{}/v1/extensions", host_client.addr))
            .query(&[("name", extension_name)])
            .body(compress_zstd(&extension_bytes[..])?)
            .header(X_CORRELATION_ID, correlation_id.as_str())
            .header(header::CONTENT_ENCODING, "zstd")
            .header(
                header::AUTHORIZATION,
                format!("Bearer {}", b64.encode(&access_token)),
            )
            .send()
            .await?
            .bytes()
            .await?;

        tracing::info!("successfully uploaded extension '{extension_name}'.");
    } else {
        tracing::warn!("no extension matching name '{extension_name}'.");
    }

    Ok(())
}

pub async fn upload_all(
    host_client: &OrdinaryHostClient<'_>,
    proj_path: &str,
) -> anyhow::Result<()> {
    let config = OrdinaryHostConfig::get(proj_path, true)?;
    config.validate()?;

    let correlation_id = host_client
        .correlation_id
        .unwrap_or(uuid::Uuid::new_v4())
        .to_string();

    for extension_config in &config.extensions {
        let access_token = host_client
            .host_get_access(None, Some(correlation_id.clone()))
            .await?;

        let extension_bytes = get_extension_bin(proj_path, extension_config)?;

        tracing::info!(
            nm = %extension_config.name_validated(),
            "uploading...",
        );

        host_client
            .client
            .put(format!("{}/v1/extensions", host_client.addr))
            .query(&[("name", extension_config.name_validated())])
            .body(compress_zstd(&extension_bytes[..])?)
            .header(X_CORRELATION_ID, correlation_id.as_str())
            .header(header::CONTENT_ENCODING, "zstd")
            .header(
                header::AUTHORIZATION,
                format!("Bearer {}", b64.encode(&access_token)),
            )
            .send()
            .await?
            .bytes()
            .await?;
    }

    if config.extensions.is_empty() {
        tracing::warn!("no extensions to upload.");
    } else {
        tracing::info!("successfully uploaded all extensions.");
    }

    Ok(())
}

fn get_extension_bin(
    proj_path: &str,
    extension_config: &HostExtensionConfig,
) -> anyhow::Result<Vec<u8>> {
    let bin_path = match extension_config.ffi_validated().version {
        FfiVersion::V1 => {
            let build_dir = if let Some(reference) = &extension_config.r#ref {
                let Some(reference_dir) = Path::new(reference).parent() else {
                    bail!("no parent dir for reference on template '{reference}'");
                };
                reference_dir
            } else {
                Path::new(proj_path)
            };

            build_dir.join(
                extension_config
                    .bin
                    .as_ref()
                    .expect("missing 'bin' path. cannot upload"),
            )
        }
    };

    let extension_bytes = fs_err::read(bin_path)?;
    Ok(extension_bytes)
}
