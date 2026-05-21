// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::client::{OrdinaryApiClient, compress_zstd};
use anyhow::bail;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use bytes::Bytes;
use hashbrown::HashSet;
use hyper::StatusCode;
use ordinary_config::{OrdinaryApiLimits, OrdinaryConfig};
use ordinary_monitor::LogFileMetadata;
use ordinary_monitor::client::{IndexDbs, OrdinaryMonitorClient};
use ordinary_types::flexbuffer_reader_to_json;
use reqwest::Response;
use serde_json::Value;
use tracing::Instrument;
use uuid::Uuid;

fn set_contacts(app_config: &mut OrdinaryConfig) -> anyhow::Result<()> {
    if app_config.contacts.is_none()
        || app_config
            .contacts
            .as_ref()
            .is_some_and(std::vec::Vec::is_empty)
    {
        if let Ok(contacts) = std::env::var("ORDINARY_CONTACTS") {
            app_config.contacts = Some(
                contacts
                    .split(',')
                    .map(ToString::to_string)
                    .collect::<Vec<String>>(),
            );
        } else {
            bail!(
                r#""contacts" array is empty in `ordinary.json` and no `ORDINARY_CONTACTS` environment variable is present.
add email address(es) to "contacts" array or [comma delimited] to `ORDINARY_CONTACTS` (e.g. ORDINARY_CONTACTS=qwer@example.com,asdf@example.com)."#
            );
        }
    }

    Ok(())
}

async fn check_limits(
    api_client: &OrdinaryApiClient<'_>,
    correlation_id: &str,
    app_config: &mut OrdinaryConfig,
) -> anyhow::Result<()> {
    let api_limits: OrdinaryApiLimits = api_client
        .client
        .get(format!("{}/.ordinary/limits", api_client.addr))
        .header("x-correlation-id", correlation_id)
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
    Ok(())
}

async fn check_port(res: Response) -> anyhow::Result<u16> {
    let status = res.status();
    let res = res.bytes().await?;

    if res.len() == 2 {
        let port = u16::from_be_bytes([res[0], res[1]]);

        match status {
            StatusCode::OK => {
                if port > 0 {
                    tracing::info!("success. running on port: {port}");
                } else {
                    tracing::info!("success");
                }
            }
            _ => {
                if port > 0 {
                    tracing::warn!("operation invalid. status: {status}, running on port: {port}");
                } else {
                    tracing::warn!("operation invalid. status: {status}");
                }
            }
        }

        Ok(port)
    } else if !res.is_empty() {
        let message = std::str::from_utf8(&res)?;
        bail!("operation failed. status: {status}, message: {message}")
    } else {
        bail!("operation failed. status: {status}")
    }
}

pub async fn deploy(api_client: &OrdinaryApiClient<'_>, proj_path: &str) -> anyhow::Result<u16> {
    let correlation_id = api_client
        .correlation_id
        .unwrap_or(Uuid::new_v4())
        .to_string();

    let mut app_config = OrdinaryConfig::get(proj_path)?.for_send()?;
    app_config.validate()?;

    set_contacts(&mut app_config)?;
    check_limits(api_client, &correlation_id, &mut app_config).await?;

    let access_token = api_client
        .get_access(None, Some(correlation_id.clone()))
        .await?;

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

    check_port(res).await
}

pub async fn patch(api_client: &OrdinaryApiClient<'_>, proj_path: &str) -> anyhow::Result<u16> {
    let correlation_id = api_client
        .correlation_id
        .unwrap_or(Uuid::new_v4())
        .to_string();

    let mut app_config = OrdinaryConfig::get(proj_path)?.for_send()?;
    app_config.validate()?;

    set_contacts(&mut app_config)?;
    check_limits(api_client, &correlation_id, &mut app_config).await?;

    let access_token = api_client
        .get_access(None, Some(correlation_id.clone()))
        .await?;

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

    check_port(res).await
}

pub async fn kill(api_client: &OrdinaryApiClient<'_>, proj_path: &str) -> anyhow::Result<()> {
    let correlation_id = api_client.correlation_id.map(|id| id.to_string());

    let config = OrdinaryConfig::get(proj_path)?;

    let access_token = api_client.get_access(None, correlation_id.clone()).await?;

    tracing::info!("killing app...");
    let mut req = api_client
        .client
        .put(format!("{}/v1/app/kill", api_client.addr))
        .query(&[("d", config.domain)])
        .header("Content-Encoding", "zstd")
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(access_token)),
        );

    if let Some(correlation_id) = correlation_id {
        req = req.header("x-correlation-id", correlation_id);
    }

    req.send().await?;

    tracing::info!("app killed.");

    Ok(())
}

pub async fn restart(api_client: &OrdinaryApiClient<'_>, proj_path: &str) -> anyhow::Result<u16> {
    let correlation_id = api_client.correlation_id.map(|id| id.to_string());

    let config = OrdinaryConfig::get(proj_path)?;

    let access_token = api_client.get_access(None, correlation_id.clone()).await?;

    tracing::info!("restarting app...");
    let mut req = api_client
        .client
        .post(format!("{}/v1/app/restart", api_client.addr))
        .query(&[("d", config.domain)])
        .header("Content-Encoding", "zstd")
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(access_token)),
        );

    if let Some(correlation_id) = correlation_id {
        req = req.header("x-correlation-id", correlation_id);
    }

    let res = req.send().await?;

    check_port(res).await
}

pub fn logs_local_metadata(proj_path: &str) -> anyhow::Result<Vec<LogFileMetadata>> {
    let config = OrdinaryConfig::get(proj_path)?;
    let monitor_client = OrdinaryMonitorClient::new(&config.domain, vec![IndexDbs::Tantivy])?;

    monitor_client.metadata()
}

pub async fn logs_remote_metadata(
    api_client: &OrdinaryApiClient<'_>,
    proj_path: &str,
    correlation_id: Option<String>,
) -> anyhow::Result<Vec<LogFileMetadata>> {
    tracing::info!("fetching logs metadata...");

    let correlation_id = correlation_id.unwrap_or(
        api_client
            .correlation_id
            .unwrap_or(Uuid::new_v4())
            .to_string(),
    );

    let config = OrdinaryConfig::get(proj_path)?;

    let span = tracing::info_span!("metadata");

    async {
        let params = vec![("d", config.domain)];

        let access_token = api_client
            .get_access(None, Some(correlation_id.clone()))
            .await?;

        let metadata_req = api_client
            .client
            .get(format!("{}/v1/app/logs/metadata", api_client.addr))
            .query(&params)
            .header(
                "Authorization",
                format!("Bearer {}", b64.encode(&access_token)),
            )
            .header("x-correlation-id", correlation_id.clone());

        let metadata_res = metadata_req.send().await?;
        tracing::info!("fetched");

        let mut log_files_metadata: Vec<LogFileMetadata> = metadata_res.json().await?;
        log_files_metadata.sort_by(|a, b| a.name.cmp(&b.name));
        anyhow::Ok(log_files_metadata)
    }
    .instrument(span)
    .await
}

#[allow(clippy::missing_panics_doc, clippy::ref_option)]
pub async fn logs_sync(
    api_client: &OrdinaryApiClient<'_>,
    proj_path: &str,
    force: Option<bool>,
    file: Option<&str>,
) -> anyhow::Result<()> {
    tracing::info!("syncing logs...");

    let correlation_id = api_client
        .correlation_id
        .unwrap_or(Uuid::new_v4())
        .to_string();

    let config = OrdinaryConfig::get(proj_path)?;
    let monitor_client = OrdinaryMonitorClient::new(&config.domain, vec![IndexDbs::Tantivy])?;

    if let Some(name) = file {
        let mut params = vec![("d", config.domain.clone())];
        let span = tracing::info_span!("file", %name, cursor = tracing::field::Empty);

        async {
            let span = tracing::info_span!("sync");

            let file_bytes =
                async { fetch_log_file(api_client, &correlation_id, &mut params, name).await }
                    .instrument(span)
                    .await?;

            monitor_client.store(name, file_bytes.as_ref(), true)?;
            monitor_client.tantivy_index(name, &None, true)?;

            anyhow::Ok(())
        }
        .instrument(span)
        .await?;

        return Ok(());
    }

    let remote_files_metadata =
        logs_remote_metadata(api_client, proj_path, Some(correlation_id.clone())).await?;

    for remote_file_metadata in &remote_files_metadata {
        let mut params = vec![("d", config.domain.clone())];

        let name = remote_file_metadata.name.clone();
        let (cursor, force) = if force == Some(true) {
            (Some(0), true)
        } else {
            (monitor_client.should_refetch(remote_file_metadata)?, false)
        };

        let span = tracing::info_span!("file", %name, cursor = tracing::field::Empty);

        if let Some(c) = cursor {
            if c > 0 {
                params.push(("c", c.to_string()));
                span.record("cursor", c);
            }
        } else {
            tracing::info!("skipping");
            continue;
        }

        async {
            let span = tracing::info_span!("sync");

            let file_bytes =
                async { fetch_log_file(api_client, &correlation_id, &mut params, &name).await }
                    .instrument(span)
                    .await?;

            if force {
                monitor_client.store(&name, file_bytes.as_ref(), true)?;
                monitor_client.tantivy_index(&name, &None, true)?;
            } else {
                monitor_client.store(&name, file_bytes.as_ref(), false)?;
                monitor_client.tantivy_index(&name, &cursor, false)?;
            }

            anyhow::Ok(())
        }
        .instrument(span)
        .await?;
    }

    Ok(())
}

async fn fetch_log_file(
    api_client: &OrdinaryApiClient<'_>,
    correlation_id: &str,
    params: &mut Vec<(&str, String)>,
    name: &str,
) -> anyhow::Result<Bytes> {
    tracing::info!("fetching");

    let access_token = api_client
        .get_access(None, Some(correlation_id.to_string()))
        .await?;

    let file_req = api_client
        .client
        .get(format!("{}/v1/app/logs/files/{name}", api_client.addr))
        .query(&params)
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(&access_token)),
        )
        .header("x-correlation-id", correlation_id);

    let file_res = file_req.send().await?;
    let status = file_res.status();

    if status.is_success() {
        let file_bytes = file_res.bytes().await?;
        tracing::info!("fetched");
        Ok(file_bytes)
    } else {
        let message = file_res.text().await?;
        tracing::error!(%status, %message, "failed request");
        bail!("bad request");
    }
}

#[allow(clippy::missing_panics_doc, clippy::ref_option)]
pub fn logs_search(
    proj_path: &str,
    query: &str,
    format: &str,
    limit: &Option<usize>,
) -> anyhow::Result<String> {
    let config = OrdinaryConfig::get(proj_path)?;
    let monitor_client = OrdinaryMonitorClient::new(&config.domain, vec![IndexDbs::Tantivy])?;

    match format {
        "all" => monitor_client.tantivy_search_all(query),
        "top" => monitor_client.tantivy_search_top(query, limit),
        "count" => Ok(monitor_client.tantivy_search_count(query)?.to_string()),
        _ => bail!("invalid format '{format}' -- try 'all', 'top' or 'count'"),
    }
}

pub async fn accounts_list(
    api_client: &OrdinaryApiClient<'_>,
    proj_path: &str,
) -> anyhow::Result<String> {
    let correlation_id = api_client.correlation_id.map(|id| id.to_string());

    let config = OrdinaryConfig::get(proj_path)?;

    let access_token = api_client.get_access(None, correlation_id.clone()).await?;

    tracing::info!("fetching...");
    let mut req = api_client
        .client
        .get(format!("{}/v1/app/accounts", api_client.addr))
        .query(&[("d", config.domain)])
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(access_token)),
        );

    if let Some(correlation_id) = correlation_id {
        req = req.header("x-correlation-id", correlation_id);
    }

    let res = req.send().await?.bytes().await?;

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
