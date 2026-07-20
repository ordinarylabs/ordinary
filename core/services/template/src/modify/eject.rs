// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::modify;
use crate::modify::file_ext_from_mime;
use anyhow::bail;
use ordinary_config::{
    BindgenLang, ManagedTemplate, OrdinaryConfig, TemplateFfi, TemplateFfiSerialization,
    TemplateFfiVersion,
};
use std::path::Path;
use tracing::instrument;

#[instrument(skip(proj_path))]
pub fn eject(proj_path: &Path, name: &str) -> anyhow::Result<()> {
    let app_config = OrdinaryConfig::get(proj_path, true)?;
    app_config.validate()?;

    let Some(template_configs) = &app_config.templates else {
        bail!("no templates exist");
    };

    let Some(template_config) = template_configs
        .iter()
        .find(|tc| tc.name_validated() == name)
    else {
        bail!("template does not exist");
    };

    let Some(managed) = &template_config.managed else {
        bail!("template is not managed");
    };

    let Some(reference) = &template_config.r#ref else {
        bail!("ejecting from managed templates is only supported if they're 'ref'");
    };

    let ref_path = Path::new(reference);

    let Some(template_dir) = ref_path.parent() else {
        bail!("no ref parent dir");
    };
    let template_hidden_dir = template_dir.join(".ordinary").join(name);

    modify::generate_component(
        name,
        managed,
        true,
        template_dir,
        &template_hidden_dir,
        file_ext_from_mime(template_config.mime_validated()),
    )?;

    let mut template_config = template_config.clone();

    match managed {
        ManagedTemplate::V2RustAskama => {
            template_config.ffi = Some(TemplateFfi {
                version: TemplateFfiVersion::V2,
                serialization: TemplateFfiSerialization::FlexBufferVector,
            });
            template_config.managed = None;
            template_config.bindgen = Some(BindgenLang::Rust);
            template_config.build = Some(vec![vec!["sh".into(), "build.sh".into()]]);
            template_config.bin = Some(format!(".ordinary/{name}/component.wasm"));
        }
    }

    let template_json = serde_json::to_string_pretty(&template_config)?;
    fs_err::write(ref_path, template_json.as_bytes())?;

    Ok(())
}
