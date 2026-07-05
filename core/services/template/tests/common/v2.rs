// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use bytes::Bytes;
use hashbrown::HashMap;
use ordinary_auth::Auth;
use ordinary_config::{ContentDefinition, Global, ModelConfig, OrdinaryConfig, TemplateConfig};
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
    let mut config_v2_bytes = include_bytes!("../component/template.json").to_vec();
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
        model_map,
        content_map,
        Engine::default(),
        storage,
    )?;

    let res = template_v2
        .render("example.com", "test".to_string(), None, None, None, &None)
        .await?;

    assert_eq!(res, TemplateResult::Result(Bytes::from_static(b"{\"domain\":\"example.com\",\"version\":\"0.0.0\",\"canonical\":\"example.com\",\"globals\":{\"test_global\":\"hello!\"},\"fields\":{\"test_template_field\":\"hi!\"},\"host\":\"example.com\"}")));
    Ok(())
}
