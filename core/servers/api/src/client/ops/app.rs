// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::client::{OrdinaryApiClient, compress_zstd};
use anyhow::bail;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use bytes::Buf;
use fs_err::read_to_string;
use hashbrown::HashSet;
use ordinary_config::{OrdinaryApiLimits, OrdinaryConfig};
use ordinary_types::flexbuffer_reader_to_json;
use serde_json::Value;
use std::io::BufRead;
use std::path::Path;

pub async fn deploy(api_client: &OrdinaryApiClient<'_>, proj_path: &str) -> anyhow::Result<u16> {
    let correlation_id = uuid::Uuid::new_v4().to_string();

    let path = Path::new(proj_path).join("ordinary.json");
    let config_json = read_to_string(path)?;

    let mut app_config: OrdinaryConfig = serde_json::from_str(config_json.as_str())?;

    if app_config.contacts.is_empty() {
        let contacts = std::env::var("CONTACTS")?
            .split(',')
            .map(ToString::to_string)
            .collect::<Vec<String>>();

        app_config.contacts = contacts;
    }

    let api_limits: OrdinaryApiLimits = api_client
        .client
        .get(format!("{}/.ordinary/limits", api_client.addr))
        .header("x-correlation-id", correlation_id.as_str())
        .send()
        .await?
        .json()
        .await?;

    let privileged_domains = api_limits
        .privileged_domains
        .iter()
        .cloned()
        .collect::<HashSet<_>>();
    app_config.check_config_against_limits(&api_limits, &privileged_domains)?;

    let access_token = api_client.get_access(None).await?;

    tracing::info!("deploying app...");

    let res = api_client
        .client
        .post(format!("{}/v1/app/deploy", api_client.addr))
        .body(compress_zstd(
            serde_json::to_string(&app_config)?.as_bytes(),
        )?)
        .header("x-correlation-id", correlation_id)
        .header("Content-Encoding", "zstd")
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(access_token)),
        )
        .header("Content-Type", "application/json")
        .send()
        .await?;

    let deploy_status = res.status();
    let deploy_res = res.bytes().await?;

    if deploy_res.len() == 2 {
        let port = u16::from_be_bytes([deploy_res[0], deploy_res[1]]);

        tracing::info!("app deployed.");
        Ok(port)
    } else {
        bail!("response is not a port number. status: {deploy_status}")
    }
}

pub async fn patch(api_client: &OrdinaryApiClient<'_>, proj_path: &str) -> anyhow::Result<u16> {
    let correlation_id = uuid::Uuid::new_v4().to_string();

    let path = Path::new(proj_path).join("ordinary.json");
    let config_json = read_to_string(path)?;

    let mut app_config: OrdinaryConfig = serde_json::from_str(config_json.as_str())?;

    if app_config.contacts.is_empty() {
        let contacts = std::env::var("CONTACTS")?
            .split(',')
            .map(ToString::to_string)
            .collect::<Vec<String>>();

        app_config.contacts = contacts;
    }

    let api_limits: OrdinaryApiLimits = api_client
        .client
        .get(format!("{}/.ordinary/limits", api_client.addr))
        .header("x-correlation-id", correlation_id.as_str())
        .send()
        .await?
        .json()
        .await?;

    let privileged_domains = api_limits
        .privileged_domains
        .iter()
        .cloned()
        .collect::<HashSet<_>>();
    app_config.check_config_against_limits(&api_limits, &privileged_domains)?;

    let access_token = api_client.get_access(None).await?;

    tracing::info!("patching app...");
    let res = api_client
        .client
        .patch(format!("{}/v1/app/patch", api_client.addr))
        .body(compress_zstd(
            serde_json::to_string(&app_config)?.as_bytes(),
        )?)
        .header("x-correlation-id", correlation_id)
        .header("Content-Encoding", "zstd")
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(access_token)),
        )
        .header("Content-Type", "application/json")
        .send()
        .await?;

    let patch_status = res.status();
    let patch_res = res.bytes().await?;

    if patch_res.len() == 2 {
        let port = u16::from_be_bytes([patch_res[0], patch_res[1]]);

        tracing::info!("app patched.");
        Ok(port)
    } else {
        bail!("response is not a port number. status {patch_status}")
    }
}

pub async fn kill(api_client: &OrdinaryApiClient<'_>, proj_path: &str) -> anyhow::Result<()> {
    let path = Path::new(proj_path).join("ordinary.json");
    let config_json = read_to_string(path)?;

    let config: OrdinaryConfig = serde_json::from_str(&config_json)?;

    let access_token = api_client.get_access(None).await?;

    tracing::info!("killing app...");
    api_client
        .client
        .put(format!("{}/v1/app/kill", api_client.addr))
        .query(&[("d", config.domain)])
        .header("Content-Encoding", "zstd")
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(access_token)),
        )
        .send()
        .await?
        .bytes()
        .await?;

    tracing::info!("app killed.");

    Ok(())
}

pub async fn restart(api_client: &OrdinaryApiClient<'_>, proj_path: &str) -> anyhow::Result<u16> {
    let path = Path::new(proj_path).join("ordinary.json");
    let config_json = read_to_string(path)?;

    let config: OrdinaryConfig = serde_json::from_str(&config_json)?;

    let access_token = api_client.get_access(None).await?;

    tracing::info!("restarting app...");
    let res = api_client
        .client
        .post(format!("{}/v1/app/restart", api_client.addr))
        .query(&[("d", config.domain)])
        .header("Content-Encoding", "zstd")
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(access_token)),
        )
        .send()
        .await?;

    let restart_status = res.status();
    let restart_res = res.bytes().await?;

    if restart_res.len() == 2 {
        let port = u16::from_be_bytes([restart_res[0], restart_res[1]]);

        tracing::info!("app patched.");
        Ok(port)
    } else {
        bail!("response is not a port number. status: {restart_status}")
    }
}

#[allow(clippy::missing_panics_doc, clippy::ref_option)]
pub async fn logs(
    api_client: &OrdinaryApiClient<'_>,
    proj_path: &str,
    query: &str,
    format: &str,
    limit: &Option<usize>,
) -> anyhow::Result<Value> {
    tracing::info!("fetching logs...");

    let path = Path::new(proj_path).join("ordinary.json");
    let config_json = read_to_string(path)?;

    let config: OrdinaryConfig = serde_json::from_str(&config_json)?;

    let access_token = api_client.get_access(None).await?;

    let mut params = vec![
        ("d", config.domain),
        ("q", query.to_string()),
        ("f", format.to_string()),
    ];

    if let Some(limit) = limit {
        params.push(("l", limit.to_string()));
    }

    let res = api_client
        .client
        .get(format!("{}/v1/app/logs", api_client.addr))
        .query(&params)
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(&access_token)),
        )
        .send()
        .await?;

    tracing::info!("fetched");

    if matches!(format, "all" | "top") {
        let lines = res.bytes().await?.reader().lines();

        let mut json = Vec::new();

        for line in lines {
            let line: Value = serde_json::from_str(line?.as_str())?;
            json.push(line);
        }

        json.sort_by(|a, b| {
            let a = a
                .get("timestamp")
                .expect("no timestamp")
                .as_array()
                .expect("timestamp not string")
                .first()
                .expect("no timestamp")
                .as_str()
                .expect("not string");
            let b = b
                .get("timestamp")
                .expect("no timestamp")
                .as_array()
                .expect("timestamp not string")
                .first()
                .expect("no timestamp")
                .as_str()
                .expect("not string");

            a.cmp(b)
        });

        Ok(Value::Array(json))
    } else {
        let count = res.text().await?.parse::<usize>()?;
        Ok(Value::Number(count.into()))
    }
}

pub async fn accounts_list(
    api_client: &OrdinaryApiClient<'_>,
    proj_path: &str,
) -> anyhow::Result<String> {
    let path = Path::new(proj_path).join("ordinary.json");
    let config_json = read_to_string(path)?;

    let config: OrdinaryConfig = serde_json::from_str(&config_json)?;

    let access_token = api_client.get_access(None).await?;

    tracing::info!("fetching...");
    let res = api_client
        .client
        .get(format!("{}/v1/app/accounts", api_client.addr))
        .query(&[("d", config.domain)])
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(access_token)),
        )
        .send()
        .await?
        .bytes()
        .await?;

    let root = flexbuffers::Reader::get_root(&res[..])?;

    let mut out = vec![];

    for account in &root.as_vector() {
        let mut account_out = vec![];

        let account_name_bytes = account
            .as_vector()
            .idx(0)
            .as_vector()
            .iter()
            .map(|v| v.as_u8())
            .collect::<Vec<u8>>();

        let account_name = std::str::from_utf8(&account_name_bytes)?;
        account_out.push(Value::from(account_name));

        if let Some(auth_config) = &config.auth {
            for claim_field in &auth_config.access_token.claims {
                let json_val = flexbuffer_reader_to_json(
                    &claim_field.kind,
                    &account.as_vector().idx(claim_field.idx as usize),
                )?;
                account_out.push(json_val);
            }
        }

        out.push(account_out);
    }

    tracing::info!("done.");

    Ok(serde_json::to_string(&out)?)
}
