// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use bytes::Bytes;
use hashbrown::HashMap;
use ordinary_auth::Auth;
use ordinary_config::{ContentDefinition, Global, ModelConfig, TemplateConfig};
use ordinary_storage::Storage;
use ordinary_template::{OrdinaryTemplate, TemplateResult};
use ordinary_types::Kind;
use serde_json::Value;
use std::error::Error;
use std::path::Path;
use std::sync::Arc;
use wasmtime::Engine;

pub async fn test(
    auth: Arc<Auth>,
    storage: Arc<Storage>,
    model_map: &mut HashMap<String, ModelConfig>,
    content_map: &mut HashMap<String, ContentDefinition>,
) -> Result<(), Box<dyn Error>> {
    let mut config_v2_bytes = include_bytes!("../test/template.json").to_vec();
    let mut config_v2: TemplateConfig = simd_json::from_slice(config_v2_bytes.as_mut_slice())?;
    config_v2.load_managed();

    let globals = vec![Global {
        name: "test_global".into(),
        kind: Kind::String,
        value: Value::String("hello!".into()),
    }];

    ordinary_template::build::v2::build(
        &config_v2,
        Path::new("tests/test"),
        Some(&globals),
        content_map,
        model_map,
        None,
        None,
        true,
    )?;

    let mut builder = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
    let mut builder_vec = builder.start_vector();
    builder_vec.push("");
    builder_vec.push(flexbuffers::Blob(
        fs_err::read(
            Path::new("tests")
                .join("test")
                .join(config_v2.bin.as_ref().expect("'bin' is not defined")),
        )?
        .as_slice(),
    ));

    builder_vec.end_vector();

    let template_v2 = OrdinaryTemplate::new(
        "example.com",
        "0.0.0",
        "example.com",
        Some(globals),
        false,
        false,
        false,
        Some(Bytes::copy_from_slice(builder.view())),
        config_v2,
        auth,
        model_map,
        content_map,
        Engine::default(),
        storage,
    )
    .await?;

    let res = template_v2
        .render("example.com", "test", None, None, None, None, None, None)
        .await?;

    assert_eq!(res, TemplateResult::Result(Bytes::from_static(b"<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n    <meta charset=\"UTF-8\">\n    <title>Title</title>\n</head>\n<body>\n<h1>{\"all_content\":[{\"field_one\":\"hello 3e9e50d7-69e0-4506-b916-7de94324d09b\"},{\"field_one\":\"hello a68c6ead-5dab-4ff8-9a2c-db5aaea0964e\"},{\"field_one\":\"hello e3e12f19-4316-4905-b6bb-d3c08062c7c2\"}]}</h1>\n</body>\n</html>")));
    Ok(())
}
