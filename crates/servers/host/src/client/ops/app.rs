// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::PortsResponse;
use crate::client::{OrdinaryHostClient, compress_zstd};
use anyhow::bail;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use hashbrown::HashSet;
use hyper::StatusCode;
use ordinary_config::{OrdinaryAppConfig, OrdinaryHostLimits};
use ordinary_types::flexbuffer_reader_to_json;
use reqwest::Response;
use serde_json::Value;
use tracing::instrument;
use uuid::Uuid;

fn set_contacts(app_config: &mut OrdinaryAppConfig) -> anyhow::Result<()> {
    if app_config.contacts.is_none() || app_config.contacts.as_ref().is_some_and(Vec::is_empty) {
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

#[instrument(name = "limits", skip_all)]
async fn check_limits(
    host_client: &OrdinaryHostClient<'_>,
    correlation_id: &str,
    app_config: &mut OrdinaryAppConfig,
) -> anyhow::Result<()> {
    let host_limits: OrdinaryHostLimits = host_client
        .client
        .get(format!("{}/v1/limits", host_client.addr))
        .header("x-correlation-id", correlation_id)
        .send()
        .await?
        .json()
        .await?;

    let privileged_domains = host_limits
        .privileged_domains
        .iter()
        .cloned()
        .collect::<HashSet<_>>();
    app_config.check_config_against_limits(
        Some(host_client.host()),
        &host_limits,
        &privileged_domains,
    )?;
    Ok(())
}

async fn check_ports(res: Response) -> anyhow::Result<PortsResponse> {
    let status = res.status();

    if status == StatusCode::OK {
        let ports_res: PortsResponse = res.json().await?;

        if let Some(app_port) = &ports_res.app {
            #[cfg(tracing_unstable)]
            let proxy_ports = ports_res
                .proxies
                .as_ref()
                .map(|p| tracing::field::valuable(p));
            #[cfg(not(tracing_unstable))]
            let proxy_ports = ports_res.proxies.as_ref().map(|p| tracing::field::debug(p));

            tracing::info!(app.port = app_port, proxy.ports = proxy_ports, "success");
        } else {
            tracing::info!("success");
        }

        Ok(ports_res)
    } else {
        let res = res.bytes().await?;

        if !res.is_empty() {
            let message = std::str::from_utf8(&res)?;
            bail!("operation failed. status: {status}, message: {message}")
        }

        bail!("operation failed. status: {status}")
    }
}

pub async fn deploy(
    host_client: &OrdinaryHostClient<'_>,
    proj_path: &str,
    tls_staging: bool,
    skip_limits_check: bool,
) -> anyhow::Result<PortsResponse> {
    let correlation_id = host_client
        .correlation_id
        .unwrap_or(Uuid::new_v4())
        .to_string();

    let host = host_client.host();

    let mut app_config = OrdinaryAppConfig::get(proj_path, Some(host), true)?;

    app_config.validate(Some(host))?;
    app_config = app_config.for_send()?;

    set_contacts(&mut app_config)?;

    if !skip_limits_check {
        check_limits(host_client, &correlation_id, &mut app_config).await?;
    }

    let access_token = host_client
        .host_get_access(None, Some(correlation_id.clone()))
        .await?;

    let mut query = vec![];

    if tls_staging {
        query.push(("tls_staging", true));
    }

    tracing::info!("deploying app...");

    let res = host_client
        .client
        .put(format!("{}/v1/app/deploy", host_client.addr))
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
        .query(&query)
        .send()
        .await?;

    check_ports(res).await
}

pub async fn kill(host_client: &OrdinaryHostClient<'_>, proj_path: &str) -> anyhow::Result<()> {
    let correlation_id = host_client.correlation_id.map(|id| id.to_string());

    let host = host_client.host();
    let config = OrdinaryAppConfig::get(proj_path, Some(host), true)?;

    let access_token = host_client
        .host_get_access(None, correlation_id.clone())
        .await?;

    tracing::info!("killing app...");
    let mut req = host_client
        .client
        .put(format!("{}/v1/app/kill", host_client.addr))
        .query(&[("domain", config.domain(Some(host))?)])
        .header("Content-Encoding", "zstd")
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(access_token)),
        );

    if let Some(correlation_id) = correlation_id {
        req = req.header("x-correlation-id", correlation_id);
    }

    let res = req.send().await?;

    if res.status().is_success() {
        tracing::info!("app killed.");
        Ok(())
    } else {
        bail!("{}", res.status())
    }
}

pub async fn restart(
    host_client: &OrdinaryHostClient<'_>,
    proj_path: &str,
    tls_staging: bool,
) -> anyhow::Result<PortsResponse> {
    let correlation_id = host_client.correlation_id.map(|id| id.to_string());

    let host = host_client.host();
    let config = OrdinaryAppConfig::get(proj_path, Some(host), true)?;

    let access_token = host_client
        .host_get_access(None, correlation_id.clone())
        .await?;

    let mut query = vec![("domain", config.domain(Some(host))?)];

    if tls_staging {
        query.push(("tls_staging", true.to_string()));
    }

    tracing::info!("restarting app...");
    let mut req = host_client
        .client
        .post(format!("{}/v1/app/restart", host_client.addr))
        .query(&query)
        .header("Content-Encoding", "zstd")
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(access_token)),
        );

    if let Some(correlation_id) = correlation_id {
        req = req.header("x-correlation-id", correlation_id);
    }

    let res = req.send().await?;

    check_ports(res).await
}

pub async fn erase(host_client: &OrdinaryHostClient<'_>, proj_path: &str) -> anyhow::Result<()> {
    let correlation_id = host_client.correlation_id.map(|id| id.to_string());

    let host = host_client.host();
    let config = OrdinaryAppConfig::get(proj_path, Some(host), true)?;

    let access_token = host_client
        .host_get_access(None, correlation_id.clone())
        .await?;

    tracing::info!("erasing app...");
    let mut req = host_client
        .client
        .delete(format!("{}/v1/app/erase", host_client.addr))
        .query(&[("domain", config.domain(Some(host))?)])
        .header("Content-Encoding", "zstd")
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(access_token)),
        );

    if let Some(correlation_id) = correlation_id {
        req = req.header("x-correlation-id", correlation_id);
    }

    let res = req.send().await?;

    if res.status().is_success() {
        tracing::info!("app erased.");
        Ok(())
    } else {
        bail!("{}", res.status())
    }
}

pub async fn accounts_list(
    host_client: &OrdinaryHostClient<'_>,
    proj_path: &str,
) -> anyhow::Result<String> {
    let correlation_id = host_client.correlation_id.map(|id| id.to_string());

    let host = host_client.host();
    let config = OrdinaryAppConfig::get(proj_path, Some(host), true)?;

    let access_token = host_client
        .host_get_access(None, correlation_id.clone())
        .await?;

    tracing::info!("fetching...");
    let mut req = host_client
        .client
        .get(format!("{}/v1/app/accounts", host_client.addr))
        .query(&[("domain", config.domain(Some(host))?)])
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
