// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::client::OrdinaryHostClient;
use anyhow::bail;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use bytes::Bytes;
use hyper::header;
use ordinary_config::OrdinaryAppConfig;
use ordinary_server_utils::X_CORRELATION_ID;
use ordinary_types::{flexbuffer_reader_to_json, json_to_flexbuffer_vec};
use std::path::Path;
use uuid::Uuid;

pub async fn item_put(
    host_client: &OrdinaryHostClient<'_>,
    proj_path: &str,
    model_name: &str,
    body: Bytes,
    item_uuid: Option<&str>,
) -> anyhow::Result<Uuid> {
    let correlation_id = host_client.correlation_id.map(|id| id.to_string());

    let host = host_client.host();
    let config = OrdinaryAppConfig::read_deploy(proj_path, Some(host))?;
    let model_map = config.database_model_map();

    let Some(model_config) = model_map.get(model_name) else {
        bail!("no model by that name");
    };

    let access_token = host_client
        .host_get_access(None, correlation_id.clone())
        .await?;

    let mut query = vec![
        ("domain", config.domain(Some(host))?),
        ("idx", model_config.idx.to_string()),
    ];

    if let Some(uuid) = item_uuid {
        query.push(("id", uuid.to_string()));
    }

    tracing::info!("putting...");
    let mut req = host_client
        .client
        .put(format!("{}/v1/app/database/models/items", host_client.addr))
        .query(&query)
        .header(
            header::AUTHORIZATION,
            format!("Bearer {}", b64.encode(access_token)),
        )
        .body(body);

    if let Some(correlation_id) = correlation_id {
        req = req.header(X_CORRELATION_ID, correlation_id);
    }

    let res = req.send().await?.bytes().await?;
    let uuid = Uuid::from_slice(res.as_ref())?;

    Ok(uuid)
}

pub async fn items_seed(
    host_client: &OrdinaryHostClient<'_>,
    proj_path: &str,
) -> anyhow::Result<()> {
    let host = host_client.host();
    let config = OrdinaryAppConfig::read_deploy(proj_path, Some(host))?;

    if let Some(database_config) = &config.database
        && let Some(seeds_path) = &database_config.seeds_path
    {
        let seeds_path = Path::new(proj_path).join(seeds_path);
        let items_json = std::fs::read(&seeds_path)?;

        let read_items: Vec<ordinary_types::JsonDatabaseItem> =
            serde_json::from_slice(&items_json)?;
        let model_map = config.database_model_map();

        let mut write_items = Vec::with_capacity(read_items.len());

        for item in read_items {
            if let Some(model_config) = model_map.get(&item.instance_of) {
                let mut item_builder =
                    flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
                let mut item_vector = item_builder.start_vector();

                for field in &model_config.fields {
                    if let Some(value) = item.fields.get(&field.name) {
                        json_to_flexbuffer_vec(&field.kind, value, &mut item_vector)?;
                    }
                }

                item_vector.end_vector();

                let uuid = host_client
                    .database_item_put(
                        proj_path,
                        &model_config.name,
                        Bytes::copy_from_slice(item_builder.view()),
                        item.uuid.as_deref(),
                    )
                    .await?;

                let mut write_item = item.clone();
                let uuid_string = Uuid::from_slice(uuid.as_ref())?.to_string();

                write_item.uuid = Some(uuid_string);
                write_items.push(write_item);
            }
        }

        let stringified_write_items = serde_json::to_string_pretty(&write_items)?;
        std::fs::write(seeds_path, stringified_write_items.as_bytes())?;
    }

    Ok(())
}

pub async fn items_list(
    host_client: &OrdinaryHostClient<'_>,
    proj_path: &str,
    model_name: &str,
) -> anyhow::Result<String> {
    let correlation_id = host_client.correlation_id.map(|id| id.to_string());

    let host = host_client.host();
    let config = OrdinaryAppConfig::read_deploy(proj_path, Some(host))?;
    let model_map = config.database_model_map();

    let Some(model_config) = model_map.get(model_name) else {
        bail!("no model by that name");
    };

    let access_token = host_client
        .host_get_access(None, correlation_id.clone())
        .await?;

    tracing::info!("getting...");
    let mut req = host_client
        .client
        .get(format!("{}/v1/app/database/models/items", host_client.addr))
        .query(&[
            ("domain", config.domain(Some(host))?),
            ("idx", model_config.idx.to_string()),
        ])
        .header(
            header::AUTHORIZATION,
            format!("Bearer {}", b64.encode(access_token)),
        );

    if let Some(correlation_id) = correlation_id {
        req = req.header(X_CORRELATION_ID, correlation_id);
    }

    let res = req.send().await?.bytes().await?;

    if res.is_empty() {
        let vec: Vec<u8> = vec![];
        Ok(serde_json::to_string(&vec)?)
    } else {
        let root = flexbuffers::Reader::get_root(&res[..])?;

        let mut out = vec![];

        for item in &root.as_vector() {
            let mut item_out = vec![];

            for field in &model_config.fields {
                let json_val = flexbuffer_reader_to_json(
                    &field.kind,
                    &item.as_vector().idx(field.idx as usize),
                )?;
                item_out.push(json_val);
            }

            out.push(item_out);
        }

        tracing::info!("done.");

        Ok(serde_json::to_string(&out)?)
    }
}
