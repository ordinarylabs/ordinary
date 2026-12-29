// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::client::{OrdinaryHostClient, compress_zstd};
use anyhow::bail;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use hyper::header;
use ordinary_config::{FfiVersion, FunctionConfig, OrdinaryAppConfig};
use ordinary_server_utils::X_CORRELATION_ID;
use std::path::Path;

pub async fn upload(
    host_client: &OrdinaryHostClient<'_>,
    proj_path: &str,
    function_name: &str,
) -> anyhow::Result<()> {
    let host = host_client.host();
    let config = OrdinaryAppConfig::read_deploy(proj_path, Some(host))?;

    let correlation_id = host_client
        .correlation_id
        .unwrap_or(uuid::Uuid::new_v4())
        .to_string();

    if let Some(function_configs) = &config.functions {
        if let Some(function_config) = function_configs
            .iter()
            .find(|ac| ac.name_validated() == function_name)
        {
            let access_token = host_client
                .host_get_access(None, Some(correlation_id.clone()))
                .await?;

            let function_bytes = get_function_bin(proj_path, function_config)?;

            tracing::info!(
                nm = %function_config.name_validated(),
                "uploading...",
            );

            host_client
                .client
                .put(format!("{}/v1/app/functions", host_client.addr))
                .query(&[
                    ("domain", config.domain(Some(host))?),
                    ("name", function_config.name_validated().to_string()),
                ])
                .body(compress_zstd(&function_bytes[..])?)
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

            tracing::info!(
                "successfully uploaded function '{}'.",
                function_config.name_validated()
            );
        }
    } else {
        tracing::warn!("no \"functions\" field in ordinary.json");
    }

    Ok(())
}

pub async fn upload_all(
    host_client: &OrdinaryHostClient<'_>,
    proj_path: &str,
) -> anyhow::Result<()> {
    let host = host_client.host();
    let config = OrdinaryAppConfig::read_deploy(proj_path, Some(host))?;

    let correlation_id = host_client
        .correlation_id
        .unwrap_or(uuid::Uuid::new_v4())
        .to_string();

    if let Some(function_configs) = &config.functions {
        for function_config in function_configs {
            let access_token = host_client
                .host_get_access(None, Some(correlation_id.clone()))
                .await?;

            let function_bytes = get_function_bin(proj_path, function_config)?;

            tracing::info!(
                nm = %function_config.name_validated(),
                "uploading...",
            );

            host_client
                .client
                .put(format!("{}/v1/app/functions", host_client.addr))
                .body(compress_zstd(&function_bytes[..])?)
                .query(&[
                    ("domain", config.domain(Some(host))?),
                    ("name", function_config.name_validated().to_string()),
                ])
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

        tracing::info!("all functions successfully uploaded.");
    } else {
        tracing::warn!("no \"functions\" field in ordinary.json");
    }

    Ok(())
}

fn get_function_bin(proj_path: &str, function_config: &FunctionConfig) -> anyhow::Result<Vec<u8>> {
    let bin_path = match function_config.ffi_validated().version {
        FfiVersion::V1 => {
            let build_dir = if let Some(reference) = &function_config.r#ref {
                let Some(reference_dir) = Path::new(reference).parent() else {
                    bail!("no parent dir for reference on template '{reference}'");
                };
                reference_dir
            } else {
                Path::new(proj_path)
            };

            build_dir.join(
                function_config
                    .bin
                    .as_ref()
                    .expect("missing 'bin' path. cannot upload"),
            )
        }
    };

    let function_bytes = fs_err::read(bin_path)?;
    Ok(function_bytes)
}
