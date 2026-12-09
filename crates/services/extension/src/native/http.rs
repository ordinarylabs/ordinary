// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::OrdinaryExtension;
use bytes::Bytes;
use flexbuffers::FlexBufferType;
use hashbrown::HashMap;
use http::{HeaderMap, HeaderName, HeaderValue, Method};
use ordinary_server_utils::headers::{log_request, log_response};
use ordinary_server_utils::{LatencyDisplay, WrappedRedactedHashingAlg, X_REQUEST_ID};
use reqwest::{Client, Request};
use std::sync::Arc;
use std::time::Instant;
use tracing::Instrument;
use uuid::Uuid;

#[expect(clippy::unused_async)]
pub async fn admin() -> anyhow::Result<(Bytes, u16, HashMap<String, String>)> {
    // todo: implement the admin dashboard for HTTP extension
    Ok((Bytes::new(), 404, HashMap::new()))
}

#[expect(clippy::too_many_lines)]
pub async fn call(
    ext: &OrdinaryExtension,
    op: u16,
    args: Bytes,
    log_headers: bool,
    log_ips: bool,
    redacted_hash: &Arc<Option<WrappedRedactedHashingAlg>>,
) -> anyhow::Result<(Bytes, u16, HashMap<String, String>)> {
    if let Some(reqwest_client) = &ext.reqwest_client {
        match op {
            0 => {
                let (url, headers, request_id, _) = parts_from_buffer(args.as_ref())?;

                let req = reqwest_client.get(url).headers(headers).build()?;

                send_req(
                    log_headers,
                    log_ips,
                    redacted_hash,
                    reqwest_client,
                    request_id,
                    req,
                    false,
                )
                .await
            }
            1 => {
                let (url, headers, request_id, body) = parts_from_buffer(args.as_ref())?;

                let mut req = reqwest_client.post(url).headers(headers);

                if let Some(body) = body {
                    req = req.body(body);
                }

                let req = req.build()?;

                send_req(
                    log_headers,
                    log_ips,
                    redacted_hash,
                    reqwest_client,
                    request_id,
                    req,
                    false,
                )
                .await
            }
            2 => {
                let (url, headers, request_id, body) = parts_from_buffer(args.as_ref())?;

                let mut req = reqwest_client.put(url).headers(headers);

                if let Some(body) = body {
                    req = req.body(body);
                }

                let req = req.build()?;

                send_req(
                    log_headers,
                    log_ips,
                    redacted_hash,
                    reqwest_client,
                    request_id,
                    req,
                    false,
                )
                .await
            }
            3 => {
                let (url, headers, request_id, body) = parts_from_buffer(args.as_ref())?;

                let mut req = reqwest_client.patch(url).headers(headers);

                if let Some(body) = body {
                    req = req.body(body);
                }

                let req = req.build()?;

                send_req(
                    log_headers,
                    log_ips,
                    redacted_hash,
                    reqwest_client,
                    request_id,
                    req,
                    false,
                )
                .await
            }
            4 => {
                let (url, headers, request_id, _) = parts_from_buffer(args.as_ref())?;

                let req = reqwest_client.delete(url).headers(headers).build()?;

                send_req(
                    log_headers,
                    log_ips,
                    redacted_hash,
                    reqwest_client,
                    request_id,
                    req,
                    false,
                )
                .await
            }
            5 => {
                let (url, headers, request_id, _) = parts_from_buffer(args.as_ref())?;

                let req = reqwest_client.head(url).headers(headers).build()?;

                send_req(
                    log_headers,
                    log_ips,
                    redacted_hash,
                    reqwest_client,
                    request_id,
                    req,
                    true,
                )
                .await
            }
            6 => {
                let (url, headers, request_id, body) = parts_from_buffer(args.as_ref())?;

                let mut req = reqwest_client.request(Method::QUERY, url).headers(headers);

                if let Some(body) = body {
                    req = req.body(body);
                }

                let req = req.build()?;

                send_req(
                    log_headers,
                    log_ips,
                    redacted_hash,
                    reqwest_client,
                    request_id,
                    req,
                    false,
                )
                .await
            }
            _ => Ok((Bytes::new(), 404, HashMap::new())),
        }
    } else {
        Ok((Bytes::new(), 404, HashMap::new()))
    }
}

fn parts_from_buffer(args: &[u8]) -> anyhow::Result<(&str, HeaderMap, Uuid, Option<Bytes>)> {
    let root = flexbuffers::Reader::get_root(args)?;
    let root_vec = root.as_vector();

    let url = root_vec.idx(0).as_str();

    let headers_vec = root_vec.idx(1).as_vector();
    let mut headers = HeaderMap::with_capacity(headers_vec.len() + 1);

    let request_id = Uuid::new_v4();
    headers.insert(
        X_REQUEST_ID,
        HeaderValue::from_str(request_id.to_string().as_str())?,
    );

    for pairs in &headers_vec {
        let pairs_vec = pairs.as_vector();

        let name = pairs_vec.idx(0).as_str();
        let value = pairs_vec.idx(1).as_str();

        headers.insert(
            HeaderName::from_bytes(name.as_bytes())?,
            HeaderValue::from_str(value)?,
        );
    }

    let body_reader = root_vec.idx(2);
    let body = if body_reader.flexbuffer_type() == FlexBufferType::Null {
        None
    } else {
        let body_bytes = body_reader.as_blob().0;

        if body_bytes.is_empty() {
            None
        } else {
            Some(Bytes::copy_from_slice(body_bytes))
        }
    };

    Ok((url, headers, request_id, body))
}

async fn send_req(
    log_headers: bool,
    log_ips: bool,
    redacted_hash: &Arc<Option<WrappedRedactedHashingAlg>>,
    reqwest_client: &Client,
    request_id: Uuid,
    req: Request,
    void_res_body: bool,
) -> anyhow::Result<(Bytes, u16, HashMap<String, String>)> {
    let uri = req.url();
    let host = uri.host().map(tracing::field::display);
    let query = uri.query().map(tracing::field::display);

    let span = tracing::info_span!(
        "http",
        rid = %request_id,
        host,
        method = %req.method(),
        path = %uri.path(),
        query,
    );

    let (res, status) = async {
        log_request(log_headers, log_ips, req.headers(), redacted_hash);

        let start = Instant::now();

        let res = reqwest_client.execute(req).await?;

        let status = res.status().as_u16();
        let latency = LatencyDisplay(start.elapsed().as_nanos() as f64);

        log_response(
            status,
            log_headers,
            redacted_hash,
            &latency,
            res.headers(),
            res.version(),
        );

        anyhow::Ok((res, status))
    }
    .instrument(span)
    .await?;

    let mut metadata = HashMap::new();

    for (name, value) in res.headers() {
        metadata.insert(name.as_str().to_string(), value.to_str()?.to_string());
    }

    let mut builder = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);

    if void_res_body {
        builder.build_singleton(());
    } else {
        builder.build_singleton(flexbuffers::Blob(res.bytes().await?.as_ref()));
    }

    Ok((Bytes::copy_from_slice(builder.view()), status, metadata))
}
