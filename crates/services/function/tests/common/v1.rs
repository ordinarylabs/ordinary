// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use bytes::Bytes;
use hashbrown::HashMap;
use http::{HeaderMap, HeaderValue};
use ordinary_auth::OrdinaryAuth;
use ordinary_config::{DatabaseModelConfig, FunctionConfig, OrdinaryAppConfig, ParentHostConfig};
use ordinary_function::{OrdinaryFunction, RenderMode};
use ordinary_storage::OrdinaryStorage;
use ordinary_types::flexbuffer_reader_to_json;
use serde_json::json;
use std::collections::BTreeMap;
use std::error::Error;
use std::net::{IpAddr, Ipv4Addr};
use std::path::Path;
use std::sync::Arc;
use uuid::Uuid;
use wasmtime::Engine;

pub async fn test(
    auth: &Arc<OrdinaryAuth>,
    storage: &Arc<OrdinaryStorage>,
    model_map: &mut HashMap<String, DatabaseModelConfig>,
) -> Result<(), Box<dyn Error>> {
    let mut config_v1_bytes = include_bytes!("../app/function/function.json").to_vec();

    let mut config_v1: FunctionConfig = simd_json::from_slice(config_v1_bytes.as_mut_slice())?;
    config_v1.load_bindgen();

    config_v1.r#ref = Some("function/function.json".into());

    ordinary_function::build::v1::build(
        &config_v1,
        &Path::new("tests").join("app"),
        true,
        &BTreeMap::new(),
    )?;

    let bin = fs_err::read(
        Path::new("tests")
            .join("app")
            .join("function")
            .join(config_v1.bin.as_ref().expect("'bin' is not defined")),
    )?;

    let mut builder = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
    let mut builder_vec = builder.start_vector();

    let mut params_vec = builder_vec.start_vector();
    params_vec.push("firstname,lastname");
    params_vec.push("email@example.com");

    let mut nested_obj = params_vec.start_vector();
    nested_obj.push("nested");

    nested_obj.end_vector();
    params_vec.end_vector();
    builder_vec.end_vector();

    let host = "host.example.com";

    let mut hosts = BTreeMap::new();
    hosts.insert(
        host.to_string(),
        ParentHostConfig {
            domain: "example.com".into(),
            ..Default::default()
        },
    );

    let mut app_config = OrdinaryAppConfig {
        hosts,
        ..Default::default()
    };
    app_config.load_internal(None)?;

    let function_v1 = OrdinaryFunction::new(
        Arc::new(app_config),
        false,
        Some(host),
        Some(Bytes::copy_from_slice(bin.as_slice())),
        Engine::default(),
        config_v1.clone(),
        auth.clone(),
        storage.clone(),
        model_map,
        Arc::new(HashMap::new()),
        HeaderValue::from_static("none"),
    )
    .await?;

    let rid = Uuid::new_v4().to_string();
    let mut headers = HeaderMap::new();

    headers.insert("User-Agent", "test-UA".parse()?);
    let body = Bytes::copy_from_slice(builder.view());

    let (call_res, _code, _metadata) = function_v1
        .call(
            body.clone(),
            None,
            &IpAddr::V4(Ipv4Addr::LOCALHOST),
            8080,
            "example.com",
            &http::Method::GET,
            &rid,
            &headers,
            "/template",
            "/template",
            vec![],
            None,
            Some(body.to_vec()),
        )
        .await?;

    let root = flexbuffers::Reader::get_root(call_res.as_ref())?;
    let json = flexbuffer_reader_to_json(config_v1.output_validated(), &root)?;

    let compare = json!({
        "obj_field0": "firstname,lastname",
        "obj_field1": []
    });

    assert_eq!(json, compare);

    let (render_res, _code, _metadata) = function_v1
        .render(
            body.clone(),
            RenderMode::Input(None),
            &IpAddr::V4(Ipv4Addr::LOCALHOST),
            8080,
            "example.com",
            &http::Method::GET,
            &rid,
            &headers,
            "/template",
            "/template",
            vec![],
            None,
            Some(body.to_vec()),
        )
        .await?;

    let root = flexbuffers::Reader::get_root(render_res.as_ref())?;
    let json = flexbuffer_reader_to_json(config_v1.output_validated(), &root)?;

    let compare = json!({
        "obj_field0": "firstname,lastname",
        "obj_field1": []
    });

    assert_eq!(json, compare);

    Ok(())
}
