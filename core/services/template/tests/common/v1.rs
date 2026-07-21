// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use hashbrown::HashMap;
use http::StatusCode;
use ordinary_auth::Auth;
use ordinary_config::{
    ContentDefinition, ModelConfig, TemplateConfig, TemplateFfi, TemplateFfiSerialization,
    TemplateFfiVersion,
};
use ordinary_storage::Storage;
use ordinary_template::{OrdinaryTemplate, TemplateResult};
use std::error::Error;
use std::sync::Arc;
use wasmtime::Engine;

pub async fn test(
    auth: &Arc<Auth>,
    storage: &Arc<Storage>,
    model_map: &mut HashMap<String, ModelConfig>,
    content_map: &mut HashMap<String, ContentDefinition>,
) -> Result<(), Box<dyn Error>> {
    let config_v1 = TemplateConfig {
        ffi: Some(TemplateFfi {
            version: TemplateFfiVersion::V1,
            serialization: TemplateFfiSerialization::FlexBufferVector,
        }),
        idx: Some(0),
        name: Some("test".into()),
        mime: Some("text/html".into()),
        route: Some("/test".into()),
        ..Default::default()
    };

    let template_v1 = OrdinaryTemplate::new(
        "example.com",
        "0.0.0",
        "example.com",
        None,
        false,
        false,
        false,
        None,
        config_v1,
        auth.clone(),
        model_map,
        content_map,
        Engine::default(),
        storage.clone(),
    )
    .await?;

    let res = template_v1
        .render("example.com", "test", None, None, None, None, None, None)
        .await?;

    assert_eq!(
        res,
        TemplateResult::StatusCode(StatusCode::SERVICE_UNAVAILABLE)
    );
    Ok(())
}
