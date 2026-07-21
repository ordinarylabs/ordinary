// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::build::v2::build;
use crate::modify;
use anyhow::bail;
use ordinary_config::{
    BindgenLang, ErrorConfig, ManagedTemplate, OrdinaryConfig, TemplateConfig, TemplateFfi,
    TemplateFfiSerialization, TemplateFfiVersion, TemplateRef,
};
use std::io::Write;
use std::path::Path;
use tracing::instrument;

#[allow(
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::too_many_arguments
)]
#[instrument(
    skip(proj_path, mime, managed, globals, content_refs, template_str),
    err
)]
pub fn add(
    proj_path: &Path,
    name: &str,
    route: &str,
    mime: &str,
    managed: &ManagedTemplate,
    eject: bool,
    error: bool,
    globals: Option<Vec<String>>,
    content_refs: Option<Vec<TemplateRef>>,
    template_str: Option<&str>,
) -> anyhow::Result<()> {
    if !route.starts_with('/') {
        bail!("'route' field must start with a forward slash");
    }

    let app_config_read = OrdinaryConfig::get(proj_path, true)?;
    app_config_read.validate()?;
    app_config_read.check_template_name_exists(name)?;

    let templates_dir = proj_path.join("templates");
    let template_dir = templates_dir.join(name);
    let template_hidden_dir = template_dir.join(".ordinary").join(name);

    let file_ext = modify::file_ext_from_mime(mime);

    let mut template_file_path = template_dir.join("template");
    template_file_path.add_extension(file_ext);
    let template_json_path = template_dir.join("template.json");

    if template_dir.exists() || template_file_path.exists() || template_json_path.exists() {
        bail!("template already exists");
    }

    fs_err::create_dir_all(&template_hidden_dir)?;

    modify::generate_component(
        name,
        managed,
        eject,
        &template_dir,
        &template_hidden_dir,
        file_ext,
    )?;

    let template_config = TemplateConfig {
        idx: Some(app_config_read.get_next_template_idx()),
        name: Some(name.to_owned()),
        path: Some(format!("template.{file_ext}")),
        mime: Some(mime.into()),
        route: Some(route.into()),
        minify: (file_ext == "html").then_some(true),
        managed: (!eject).then_some(managed.to_owned()),
        bindgen: eject.then_some(BindgenLang::Rust),
        build: eject.then_some(vec![vec!["sh".into(), "build.sh".into()]]),
        bin: eject.then_some(format!(".ordinary/{name}/component.wasm")),
        ffi: eject.then_some(TemplateFfi {
            version: TemplateFfiVersion::V2,
            serialization: TemplateFfiSerialization::FlexBufferVector,
        }),
        globals,
        content: content_refs,
        ..Default::default()
    };

    let template_json = serde_json::to_string_pretty(&template_config)?;
    fs_err::write(template_json_path, template_json.as_bytes())?;

    let mut template_file = fs_err::File::create(template_file_path)?;

    if let Some(template_str) = template_str {
        template_file.write_all(template_str.as_bytes())?;
    } else if file_ext == "html" {
        if error {
            template_file.write_all(
                r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <title>Title</title>
</head>
<body>
<h1>Status Code {{ rt.error.code }}</h1>
<p>{{ rt.error.message }}</p>
</body>
</html>"#
                    .as_bytes(),
            )?;
        } else {
            template_file.write_all(
                r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <title>Title</title>
</head>
<body>

</body>
</html>"#
                    .as_bytes(),
            )?;
        }
    }

    let ref_config = TemplateConfig {
        r#ref: Some(format!("templates/{name}/template.json")),
        ..Default::default()
    };

    let mut app_config_write = OrdinaryConfig::get(proj_path, false)?;

    if let Some(templates) = app_config_write.templates.as_mut() {
        templates.push(ref_config.clone());
    } else {
        app_config_write.templates = Some(vec![ref_config.clone()]);
    }

    if error {
        app_config_write.error = Some(ErrorConfig {
            template: Some(name.to_string()),
            asset: None,
        });
    }

    app_config_write.write(proj_path)?;

    let app_config_read = OrdinaryConfig::get(proj_path, true)?;
    app_config_read.validate()?;

    build(
        &ref_config,
        proj_path,
        app_config_read.globals.as_ref(),
        &app_config_read.content_map(),
        &app_config_read.model_map(),
        app_config_read.error.as_ref(),
        app_config_read.auth.as_ref(),
        true,
    )?;

    Ok(())
}
