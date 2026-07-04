// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use bytes::Bytes;
use hashbrown::HashMap;
use http::StatusCode;
use ordinary_auth::Auth;
use ordinary_config::{
    ContentDefinition, Global, OrdinaryConfig, StorageLimits, TemplateConfig, TemplateFfi,
    TemplateFfiSerialization, TemplateFfiVersion,
};
use ordinary_storage::{
    Storage,
    saferlmdb::{self, EnvBuilder},
};
use ordinary_template::{OrdinaryTemplate, TemplateResult};
use ordinary_test_utils::init_tracing_subscriber;
use ordinary_types::{ContentObject, Kind};
use serde_json::Value;
use std::{error::Error, path::Path, sync::Arc};
use wasmtime::Engine;

#[tokio::test]
async fn integration() -> Result<(), Box<dyn Error>> {
    init_tracing_subscriber("template");

    let store_dir = Path::new(".ordinary").join("store");

    if fs_err::read_dir(&store_dir).is_ok() {
        fs_err::remove_dir_all(&store_dir)?;
    }

    fs_err::create_dir_all(&store_dir)?;

    let env = Arc::new(unsafe {
        let mut env_builder = EnvBuilder::new()?;
        env_builder.set_maxreaders(126)?;
        env_builder.set_mapsize(16384 * 64 * 10)?;
        env_builder.set_maxdbs(13)?;
        env_builder.open(
            store_dir.to_str().expect("store dir to str"),
            &saferlmdb::open::Flags::empty(),
            0o600,
        )?
    });

    let auth = Arc::new(Auth::new(
        "example.com".into(),
        None,
        [0u8; 32],
        env.clone(),
    )?);

    let model_configs = vec![];

    let mut content_def_bytes = include_bytes!("def.content.json").to_vec();
    let content_def: ContentDefinition = simd_json::from_slice(content_def_bytes.as_mut_slice())?;

    let content_defs = vec![content_def];

    let storage = Arc::new(Storage::new(
        StorageLimits::default(),
        model_configs.clone(),
        content_defs.clone(),
        [0u8; 32],
        &env,
        store_dir.join("search"),
        false,
    )?);

    let mut content_objs_bytes = include_bytes!("objs.content.json").to_vec();
    let content_objects: Vec<ContentObject> =
        simd_json::from_slice(content_objs_bytes.as_mut_slice())?;

    storage.content.update(&content_objects)?;

    let mut model_map = HashMap::new();
    for model_config in model_configs {
        model_map.insert(model_config.name.clone(), model_config);
    }

    let mut content_map = HashMap::new();
    for content_def in content_defs {
        content_map.insert(content_def.name.clone(), content_def);
    }

    let config_v1 = TemplateConfig {
        ffi: TemplateFfi {
            version: TemplateFfiVersion::V1,
            serialization: TemplateFfiSerialization::FlexBufferVector,
        },
        idx: 0,
        name: "test".into(),
        mime: "text/html".into(),
        route: "/test".into(),
        ..Default::default()
    };

    let template_v1 = OrdinaryTemplate::new(
        "example.com",
        "0.0.0",
        "example.com",
        None,
        false,
        None,
        config_v1,
        auth.clone(),
        &model_map,
        &content_map,
        Engine::default(),
        storage.clone(),
    )?;

    let res = template_v1
        .render("example.com", "test".to_string(), None, None, None, &None)
        .await?;

    assert_eq!(
        res,
        TemplateResult::StatusCode(StatusCode::SERVICE_UNAVAILABLE)
    );

    let mut config_v2_bytes = include_bytes!("component/template.json").to_vec();
    let config_v2: TemplateConfig = simd_json::from_slice(config_v2_bytes.as_mut_slice())?;

    OrdinaryConfig::exec_script(
        &Path::new("tests").join("component"),
        &None,
        "template",
        "build",
        config_v2.cmds.as_ref().expect("'cmds' is not defined"),
    )?;

    let mut builder = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
    let mut builder_vec = builder.start_vector();
    builder_vec.push("");
    builder_vec.push(flexbuffers::Blob(
        fs_err::read(
            Path::new("tests")
                .join("component")
                .join(config_v2.bin.as_ref().expect("'bin' is not defined")),
        )?
        .as_slice(),
    ));

    builder_vec.end_vector();

    let template_v2 = OrdinaryTemplate::new(
        "example.com",
        "0.0.0",
        "example.com",
        Some(vec![Global {
            name: "test_global".into(),
            kind: Kind::String,
            value: Value::String("hello!".into()),
        }]),
        false,
        Some(Bytes::copy_from_slice(builder.view())),
        config_v2,
        auth,
        &model_map,
        &content_map,
        Engine::default(),
        storage,
    )?;

    let res = template_v2
        .render("example.com", "test".to_string(), None, None, None, &None)
        .await?;

    assert_eq!(res, TemplateResult::Result(Bytes::from_static(b"{\"domain\":\"example.com\",\"version\":\"0.0.0\",\"canonical\":\"example.com\",\"globals\":{\"test_global\":\"hello!\"},\"fields\":{\"test_template_field\":\"hi!\"},\"host\":\"example.com\"}")));

    Ok(())
}
