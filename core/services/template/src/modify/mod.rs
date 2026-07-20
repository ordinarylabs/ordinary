// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::build::v2::build;
use anyhow::bail;
use askama::Template;
use hashbrown::HashMap;
use ordinary_config::{
    BindgenLang, ErrorConfig, ManagedTemplate, OrdinaryConfig, TemplateConfig, TemplateFfi,
    TemplateFfiSerialization, TemplateFfiVersion,
};
use std::io::Write;
use std::path::Path;
use tracing::instrument;

static GENERATOR: &str = concat!("ordinary/", env!("CARGO_PKG_VERSION"));

const COMPONENT_WIT: &str = include_str!("templates/component/component.wit");
const CARGO_TOML: &str = include_str!("templates/component/Freight.toml");

#[derive(Template)]
#[template(path = "build.sh")]
struct BuildSh<'a> {
    name: &'a str,
    eject: bool,
}

#[derive(Template)]
#[template(path = "component/askama.toml")]
struct AskamaToml<'a> {
    name: &'a str,
    eject: bool,
}

#[derive(Template)]
#[template(path = "component/component.trs")]
struct ComponentRs<'a> {
    name: &'a str,
    eject: bool,
    ext: &'a str,
    generator: &'a str,
}

#[allow(clippy::similar_names, clippy::too_many_lines)]
#[instrument(skip(proj_path, mime, managed, eject, error))]
pub fn add(
    proj_path: &Path,
    name: &str,
    route: &str,
    mime: &str,
    managed: &ManagedTemplate,
    eject: bool,
    error: bool,
) -> anyhow::Result<()> {
    if !route.starts_with('/') {
        bail!("'route' field must start with a forward slash");
    }

    let app_config_read = OrdinaryConfig::get(proj_path, true)?;
    app_config_read.validate()?;
    app_config_read.check_template_name(name)?;

    let templates_dir = proj_path.join("templates");
    let template_dir = templates_dir.join(name);
    let template_hidden_dir = template_dir.join(".ordinary").join(name);

    let file_ext = file_ext_from_mime(mime);

    let mut template_file_path = template_dir.join("template");
    template_file_path.add_extension(file_ext);
    let template_json_path = template_dir.join("template.json");

    if template_dir.exists() || template_file_path.exists() || template_json_path.exists() {
        bail!("template already exists");
    }

    fs_err::create_dir_all(&template_hidden_dir)?;

    generate_managed_component(
        name,
        managed,
        eject,
        &templates_dir,
        &template_dir,
        &template_hidden_dir,
        file_ext,
    )?;

    let template_config = TemplateConfig {
        // todo: managed templates should be able to leave off the ffi
        ffi: Some(TemplateFfi {
            version: TemplateFfiVersion::V2,
            serialization: TemplateFfiSerialization::FlexBufferVector,
        }),
        idx: Some(app_config_read.get_next_template_idx()),
        name: Some(name.to_owned()),
        path: Some(format!("template.{file_ext}")),
        mime: Some(mime.into()),
        route: Some(route.into()),
        minify: (file_ext == "html").then_some(true),
        // todo: eject specific params should just be left blank and handled with a separate eject op
        managed: (!eject).then_some(managed.to_owned()),
        bindgen: eject.then_some(BindgenLang::Rust),
        build: eject.then_some(vec![vec!["sh".into(), "build.sh".into()]]),
        bin: eject.then_some(format!(".ordinary/{name}/component.wasm")),
        ..Default::default()
    };

    let template_json = serde_json::to_string_pretty(&template_config)?;
    fs_err::write(template_json_path, template_json.as_bytes())?;

    let mut template_file = fs_err::File::create(template_file_path)?;

    if file_ext == "html" {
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
        None,
        // no models on the newly added template, yet
        &HashMap::default(),
        // no content on the newly added template, yet
        &HashMap::default(),
        app_config_read.error.as_ref(),
        app_config_read.auth.as_ref(),
        true,
    )?;

    Ok(())
}

#[must_use]
pub fn file_ext_from_mime(mime: &str) -> &str {
    match mime {
        "text/html" | "text/html; charset=utf-8" => "html",
        "text/xml" | "application/rss+xml" => "xml",
        "text/plain" | "text/plain; charset=utf-8" => "txt",
        _ => "",
    }
}

#[allow(clippy::similar_names)]
pub fn generate_managed_component(
    name: &str,
    managed: &ManagedTemplate,
    eject: bool,
    templates_dir: &Path,
    template_dir: &Path,
    template_hidden_dir: &Path,
    file_ext: &str,
) -> anyhow::Result<()> {
    // todo: eject specific params should just be left blank and handled with a separate eject op
    let component_path = if eject {
        templates_dir.join("component")
    } else {
        template_hidden_dir.join("component")
    };

    fs_err::create_dir_all(&component_path)?;

    match managed {
        ManagedTemplate::RustAskama => {
            fs_err::write(
                component_path.join("askama.toml"),
                // todo: eject specific params should just be left blank and handled with a separate eject op
                AskamaToml { name, eject }.render()?.as_bytes(),
            )?;

            fs_err::write(
                component_path.join("component.rs"),
                ComponentRs {
                    name,
                    // todo: eject specific params should just be left blank and handled with a separate eject op
                    eject,
                    ext: file_ext,
                    generator: GENERATOR,
                }
                .render()?
                .as_bytes(),
            )?;

            fs_err::write(
                component_path.join("component.wit"),
                COMPONENT_WIT.as_bytes(),
            )?;

            fs_err::write(component_path.join("Cargo.toml"), CARGO_TOML.as_bytes())?;
        }
    }

    // todo: eject specific params should just be left blank and handled with a separate eject op
    let build_sh_path = if eject {
        template_dir.join("build.sh")
    } else {
        template_hidden_dir.join("build.sh")
    };

    fs_err::write(build_sh_path, BuildSh { name, eject }.render()?.as_bytes())?;
    Ok(())
}
