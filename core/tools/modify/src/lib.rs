#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::missing_errors_doc)]

// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

pub mod project;

use anyhow::bail;
use heck::ToTitleCase;
use ordinary_config::{
    ActionConfig, ActionFfi, ActionFfiSerialization, ActionFfiVersion, Content, ContentDefinition,
    IntegrationConfig, IntegrationProtocol, ModelConfig, OrdinaryConfig, TemplateCache,
    TemplateConfig, TemplateFfi, TemplateFfiSerialization, TemplateFfiVersion, UuidVersion,
};
use ordinary_types::{ContentObject, Field};
use std::process::Command;
use std::{io::Write, path::Path};
use tracing::instrument;

#[instrument(err)]
#[allow(
    clippy::too_many_arguments,
    clippy::used_underscore_binding,
    clippy::too_many_lines
)]
pub fn add_action(
    path: &str,
    name: &str,
    lang: &str,
    _access: (),
    _accepts: (),
    _returns: (),
    transactional: &Option<bool>,
    _protected: (),
) -> anyhow::Result<()> {
    let proj_path = Path::new(path);
    let mut app_config = OrdinaryConfig::get(path)?;

    let mut actions = app_config.actions.unwrap_or_default();

    if actions.len() <= 225 {
        let next_idx = actions.len();

        let language = match lang {
            "Rust" | "rust" | "rs" => ordinary_config::ActionLang::Rust,
            "JavaScript" | "javascript" | "JS" | "js" => ordinary_config::ActionLang::JavaScript,
            _ => bail!("language {lang} not yet supported"),
        };

        let action_dir_path = proj_path.join("actions").join(name);
        fs_err::create_dir_all(&action_dir_path)?;

        match language {
            ordinary_config::ActionLang::Rust => {
                let gitignore = "/target";

                let cargo_toml = format!(
                    r#"[workspace]

[package]
name = "action"
version = "0.1.0"
edition = "2024"

[dependencies]
ordinary = {{ path = "../../.ordinary/gen/actions/{name}" }}

[profile.release]
strip = "symbols"
lto = "fat"
opt-level = "z"
codegen-units = 1
panic = "abort"
"#
                );

                let main_rs = r#"use std::error::Error;
use ordinary::{recv_in, send_out};

fn main() -> Result<(), Box<dyn Error>> {
    let _input = recv_in()?;

    ordinary::trace(2, "Hello, Ordinary!")?;

    send_out(())
}
"#;

                let mut gitignore_file = fs_err::File::create(action_dir_path.join(".gitignore"))?;
                gitignore_file.write_all(gitignore.as_bytes())?;

                let mut cargo_toml_file = fs_err::File::create(action_dir_path.join("Cargo.toml"))?;
                cargo_toml_file.write_all(cargo_toml.as_bytes())?;

                fs_err::create_dir_all(action_dir_path.join("src"))?;
                let mut main_rs_file =
                    fs_err::File::create(action_dir_path.join("src").join("main.rs"))?;
                main_rs_file.write_all(main_rs.as_bytes())?;
            }
            ordinary_config::ActionLang::JavaScript => {
                let gitignore = r"/target
node_modules";

                let package_json = r#"{
  "name": "action",
  "version": "0.1.0",
  "main": "index.js",
  "files": [
    "index.js",
    "index.d.ts"
  ],
  "types": "client.d.ts",
  "scripts": {
    "build": "esbuild main.js --bundle --minify --outfile=index.js --target=es2020 --format=iife --global-name=action"
  },
  "devDependencies": {
    "esbuild": "0.25.10"
  }
}
                "#;

                let main_js = r#"export function main(input) {
    console.log("Hello, Ordinary!");
}"#;

                let mut gitignore_file = fs_err::File::create(action_dir_path.join(".gitignore"))?;
                gitignore_file.write_all(gitignore.as_bytes())?;

                let mut package_json_file =
                    fs_err::File::create(action_dir_path.join("package.json"))?;
                package_json_file.write_all(package_json.as_bytes())?;

                let mut main_js_file = fs_err::File::create(action_dir_path.join("main.js"))?;
                main_js_file.write_all(main_js.as_bytes())?;
            }
        }

        actions.push(ActionConfig {
            ffi: ActionFfi {
                version: ActionFfiVersion::V1,
                serialization: ActionFfiSerialization::FlexBufferVector,
            },
            idx: u8::try_from(next_idx)?,
            dir_path: format!("./actions/{name}"),
            name: name.to_string(),
            lang: language,
            access: vec![],
            accepts: ordinary_types::Kind::Void,
            returns: ordinary_types::Kind::Void,
            triggered_by: vec![],
            transactional: *transactional,
            protected: None,
            wasm_opt: None,
            timeout: None,
            cors: None,
            privileged: None,
            variables: None,
        });

        app_config.actions = Some(actions);

        let ordinary_json = serde_json::to_string_pretty(&app_config)?;

        let mut file = fs_err::File::create(proj_path.join("ordinary.json"))?;
        file.write_all(ordinary_json.as_bytes())?;
    } else {
        tracing::error!("cannot support more than 255 actions for a single project.");
    }

    Ok(())
}

#[instrument(err)]
pub fn add_template(
    path: &str,
    name: &str,
    route: &str,
    mime: &str,
    head_block: &str,
) -> anyhow::Result<()> {
    let proj_path = Path::new(path);
    let mut app_config = OrdinaryConfig::get(path)?;

    let mut templates = app_config.templates.unwrap_or_default();

    if templates.len() <= 255 {
        let next_idx = templates.len();

        let cache = Some(TemplateCache {
            stored: None,
            http: None,
        });

        let file_ext = match mime {
            "text/html" => "html",
            "text/xml" => "xml",
            "text/plain" => "txt",
            _ => "",
        };

        fs_err::create_dir_all(proj_path.join("templates"))?;

        let file_name = format!("{name}.{file_ext}");

        let mut file = fs_err::File::create(proj_path.join("templates").join(&file_name))?;
        // todo: have a default file for each extension/mime type

        match mime {
            "text/html" => {
                let default_html = format!(
                    r#"<!DOCTYPE html>
<html lang="en">

<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">

    <title>{name} | {{{{ canonical }}}}</title>
{head_block}
</head>

<body>
    <header>
        <a href="/">{{{{ canonical }}}}</a>
    </header>
    <main>
        <h1>{}</h1>
    </main>
    <hr>
    <footer>
        © 2026 Your Name | powered by&nbsp;<a href="https://codeberg.org/ordinarylabs/Ordinary">Ordinary</a>
    </footer>
</body>
"#,
                    name.to_title_case()
                );
                file.write_all(default_html.as_bytes())?;
            }
            _ => {
                file.write_all(&[][..])?;
            }
        }

        templates.push(TemplateConfig {
            ffi: TemplateFfi {
                version: TemplateFfiVersion::V1,
                serialization: TemplateFfiSerialization::FlexBufferVector,
            },
            idx: u8::try_from(next_idx)?,
            name: name.to_string(),
            // todo: verify that route begins with "/" and is valid HTTP route
            route: route.to_string(),
            // todo: check against valid mime types
            mime: mime.to_string(),
            cache,
            csp: None,
            cors: None,
            path: Some(format!("./templates/{file_name}")),
            protected: None,
            globals: None,
            flags: None,
            fields: None,
            params: None,
            content: None,
            models: None,
            actions: None,
            minify: None,
            wasm_opt: None,
            timeout: None,
            variables: None,
        });

        app_config.templates = Some(templates);

        let ordinary_json = serde_json::to_string_pretty(&app_config)?;

        let mut file = fs_err::File::create(proj_path.join("ordinary.json"))?;
        file.write_all(ordinary_json.as_bytes())?;
    } else {
        tracing::error!("cannot support more than 255 templates for a single project.");
    }

    Ok(())
}

#[instrument(err)]
pub fn add_integration(
    path: &str,
    name: &str,
    endpoint: &str,
    protocol: &str,
) -> anyhow::Result<()> {
    let proj_path = Path::new(path);
    let mut app_config = OrdinaryConfig::get(path)?;

    let mut integrations = app_config.integrations.unwrap_or_default();

    if integrations.len() <= 255 {
        let next_idx = integrations.len();

        integrations.push(IntegrationConfig {
            idx: u8::try_from(next_idx)?,
            name: name.to_string(),
            protocol: match protocol {
                "JSON" => IntegrationProtocol::Http {
                    method: "GET".to_string(),
                    headers: vec![],
                    send_encoding: ordinary_config::IntegrationProtocolHttpEncoding::Text,
                    recv_encoding: ordinary_config::IntegrationProtocolHttpEncoding::Text,
                },
                _ => bail!("invalid protocol"),
            },
            endpoint: endpoint.to_string(),
            send: ordinary_types::Kind::Json,
            recv: ordinary_types::Kind::Json,
            secrets: None,
            timeout: None,
        });

        app_config.integrations = Some(integrations);

        let ordinary_json = serde_json::to_string_pretty(&app_config)?;

        let mut file = fs_err::File::create(proj_path.join("ordinary.json"))?;
        file.write_all(ordinary_json.as_bytes())?;
    } else {
        tracing::error!("cannot support more than 255 integrations for a single project.");
    }

    Ok(())
}

#[instrument(err)]
pub fn add_content_def(path: &str, name: &String, json_fields: &str) -> anyhow::Result<()> {
    let proj_path = Path::new(path);
    let mut app_config = OrdinaryConfig::get(path)?;

    let mut file_path = "./content.json".to_string();

    let mut content_defs = if let Some(d) = app_config.content {
        file_path = d.file_path;
        d.definitions
    } else {
        let mut file = fs_err::File::create(proj_path.join("content.json"))?;
        file.write_all(b"[]")?;

        vec![]
    };

    if content_defs.len() < 255
        && let Ok(fields) = serde_json::from_str::<Vec<Field>>(json_fields)
    {
        let next_idx = u8::try_from(content_defs.len())?;

        content_defs.push(ContentDefinition {
            idx: next_idx,
            name: name.clone(),
            fields,
            lifecycle: None,
        });

        app_config.content = Some(Content {
            definitions: content_defs,
            file_path,
            update: None,
        });

        let ordinary_json = serde_json::to_string_pretty(&app_config)?;

        let mut file = fs_err::File::create(proj_path.join("ordinary.json"))?;
        file.write_all(ordinary_json.as_bytes())?;
    } else {
        tracing::error!("cannot support more than 255 content definitions for a single project.");
    }

    Ok(())
}

#[instrument(err)]
pub fn edit_content_def(
    path: &str,
    idx: u8,
    name: Option<String>,
    json_fields: &str,
) -> anyhow::Result<()> {
    let proj_path = Path::new(path);
    let mut app_config = OrdinaryConfig::get(path)?;

    if let Some(content) = app_config.content.as_mut()
        && let Some(def) = content.definitions.iter_mut().find(|v| v.idx == idx)
        && let Ok(fields) = serde_json::from_str::<Vec<Field>>(json_fields)
    {
        def.fields = fields;

        if let Some(name) = name {
            def.name = name;
        }
    }

    let ordinary_json = serde_json::to_string_pretty(&app_config)?;

    let mut file = fs_err::File::create(proj_path.join("ordinary.json"))?;
    file.write_all(ordinary_json.as_bytes())?;

    Ok(())
}

#[instrument(err)]
pub fn add_content_obj(path: &str, object_json: &String) -> anyhow::Result<()> {
    let proj_path = Path::new(path);
    let app_config = OrdinaryConfig::get(path)?;
    let new_obj: ContentObject = serde_json::from_str(object_json)?;

    if let Some(content) = app_config.content
        && let Some(content_def) = content
            .definitions
            .iter()
            .find(|d| d.name == new_obj.instance_of)
    {
        let content_json = fs_err::read_to_string(proj_path.join(&content.file_path))?;

        let mut content_objects: Vec<ContentObject> = serde_json::from_str(&content_json)?;

        if let Some(lifecycle_config) = &content_def.lifecycle
            && let Some(on_edit) = &lifecycle_config.on_add
            && let Some(before) = &on_edit.before
        {
            let path = Path::new(before);

            if path.exists() {
                let output = Command::new(path).output()?;

                if output.status.success() {
                    tracing::info!(name = %content_def.name, "before script success");
                } else {
                    tracing::error!(name = %content_def.name, "before script failed");
                }
            }
        }

        // todo: do more to verify the structure of the object is compatible with its instance_of

        content_objects.push(new_obj.clone());

        let new_objects = serde_json::to_string_pretty(&content_objects)?;

        let mut file = fs_err::File::create(proj_path.join(&content.file_path))?;
        file.write_all(new_objects.as_bytes())?;

        if let Some(lifecycle_config) = &content_def.lifecycle
            && let Some(on_add) = &lifecycle_config.on_add
            && let Some(after) = &on_add.after
        {
            let path = Path::new(after);

            if path.exists() {
                let json_obj = serde_json::to_string(&new_obj)?;
                let output = Command::new(path).arg(json_obj).output()?;

                if output.status.success() {
                    tracing::info!(name = %content_def.name, "after script success");
                } else {
                    tracing::error!(name = %content_def.name, "after script failed");
                }
            }
        }
    }

    Ok(())
}

#[instrument(err)]
pub fn edit_content_obj(path: &str, object_json: &String) -> anyhow::Result<()> {
    let proj_path = Path::new(path);
    let app_config = OrdinaryConfig::get(path)?;
    let new_obj: ContentObject = serde_json::from_str(object_json)?;

    if let Some(content) = app_config.content
        && let Some(content_def) = content
            .definitions
            .iter()
            .find(|d| d.name == new_obj.instance_of)
    {
        let content_json = fs_err::read_to_string(proj_path.join(&content.file_path))?;

        let mut content_objects: Vec<ContentObject> = serde_json::from_str(&content_json)?;

        if let Some(obj) = content_objects
            .iter_mut()
            .find(|obj| obj.uuid == new_obj.uuid && obj.instance_of == new_obj.instance_of)
        {
            if let Some(lifecycle_config) = &content_def.lifecycle
                && let Some(on_edit) = &lifecycle_config.on_edit
                && let Some(before) = &on_edit.before
            {
                let path = Path::new(before);

                if path.exists() {
                    let output = Command::new(path).output()?;

                    if output.status.success() {
                        tracing::info!(name = %content_def.name, "before script success");
                    } else {
                        tracing::error!(name = %content_def.name, "before script failed");
                    }
                }
            }

            obj.fields.clone_from(&new_obj.fields);
        }

        let new_objects = serde_json::to_string_pretty(&content_objects)?;

        let mut file = fs_err::File::create(proj_path.join(&content.file_path))?;
        file.write_all(new_objects.as_bytes())?;

        if let Some(lifecycle_config) = &content_def.lifecycle
            && let Some(on_edit) = &lifecycle_config.on_edit
            && let Some(after) = &on_edit.after
        {
            let path = Path::new(after);

            if path.exists() {
                let json_obj = serde_json::to_string(&new_obj)?;
                let output = Command::new(path).arg(json_obj).output()?;

                if output.status.success() {
                    tracing::info!(name = %content_def.name, "after script success");
                } else {
                    tracing::error!(name = %content_def.name, "after script failed");
                }
            }
        }
    }
    Ok(())
}

#[instrument(err)]
pub fn delete_content_obj(path: &str, instance_of: &str, uuid: &str) -> anyhow::Result<()> {
    let proj_path = Path::new(path);
    let app_config = OrdinaryConfig::get(path)?;

    if let Some(content) = app_config.content {
        let content_json = fs_err::read_to_string(proj_path.join(&content.file_path))?;

        let mut content_objects: Vec<ContentObject> = serde_json::from_str(&content_json)?;

        if let Some(pos) = content_objects
            .iter()
            .position(|obj| obj.uuid == uuid && obj.instance_of == instance_of)
        {
            content_objects.remove(pos);
        }

        let new_objects = serde_json::to_string_pretty(&content_objects)?;

        let mut file = fs_err::File::create(proj_path.join(&content.file_path))?;
        file.write_all(new_objects.as_bytes())?;
    }
    Ok(())
}

#[instrument(err)]
pub fn add_model(path: &str, name: &str, uuid: Option<&str>) -> anyhow::Result<()> {
    let proj_path = Path::new(path);
    let mut app_config = OrdinaryConfig::get(path)?;

    let mut models = app_config.models.unwrap_or_default();

    if models.len() <= 255 {
        let next_idx = models.len();

        models.push(ModelConfig {
            idx: u8::try_from(next_idx)?,
            name: name.to_string(),
            fields: vec![],
            uuid: match uuid {
                Some(uuid) => match uuid {
                    "v4" => Some(UuidVersion::V4),
                    "v7" => Some(UuidVersion::V7),
                    _ => bail!("invalid UUID version"),
                },
                None => None,
            },
        });

        app_config.models = Some(models);

        let ordinary_json = serde_json::to_string_pretty(&app_config)?;

        let mut file = fs_err::File::create(proj_path.join("ordinary.json"))?;
        file.write_all(ordinary_json.as_bytes())?;
    } else {
        tracing::error!("cannot support more than 255 models for a single project.");
    }

    Ok(())
}
