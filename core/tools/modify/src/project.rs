// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::add_template;
use ordinary_config::{AssetsConfig, OrdinaryConfig};
use std::io::Write;
use std::path::Path;
use tracing::instrument;

const GITIGNORE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/static/project/.gitignore"
));

const TMP_CSS: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/static/project/assets/themes/tmp.css"
));

const FAVICON: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/static/project/assets/favicon.svg"
));

#[instrument(err)]
pub fn new(path: &String, domain: &String) -> anyhow::Result<()> {
    let path = Path::new(path).join(domain);

    tracing::info!("creating project at {:?}", path);
    fs_err::create_dir_all(&path)?;

    let app_config = OrdinaryConfig {
        build: None,
        domain: domain.clone(),
        cnames: None,
        canonical: None,

        version: "0.1.0".into(),
        contacts: vec![],
        hide_contacts: None,

        storage_size: 10_000_000,

        default_timeout: None,
        csp: None,
        cors: None,

        runtime: None,

        hide_schema: None,

        obfuscation: None,
        client_rendering: None,
        client_events: None,

        port: None,
        redirect_port: None,
        logging: None,
        globals: None,
        secrets: None,

        fragments: None,
        error: None,
        assets: Some(AssetsConfig {
            dir_path: "./assets".to_string(),
            http: None,
            precompression: None,
            minify_css: None,
            minify_js: None,
            internal_cache_control_header_value: None,
        }),

        // todo: content should be set with defaults
        content: None,

        flags: None,

        templates: None,
        auth: None,
        actions: None,
        models: None,
        integrations: None,
    };

    let ordinary_json = serde_json::to_string_pretty(&app_config)?;

    let mut file = fs_err::File::create(path.join("ordinary.json"))?;
    file.write_all(ordinary_json.as_bytes())?;

    let mut file = fs_err::File::create(path.join("../../../../.gitignore"))?;
    file.write_all(GITIGNORE)?;

    let assets_dir = path.join("assets");
    let themes_dir = assets_dir.join("themes");

    fs_err::create_dir_all(&themes_dir)?;

    let mut file = fs_err::File::create(themes_dir.join("tmp.css"))?;
    file.write_all(TMP_CSS)?;

    let mut file = fs_err::File::create(assets_dir.join("favicon.svg"))?;
    file.write_all(FAVICON)?;

    if let Some(path) = path.to_str() {
        add_template(
            path,
            "index",
            "/",
            "text/html",
            r#"
    <link rel="icon" type="image/svg+xml" href="/assets/favicon.svg">
    <link rel="stylesheet" href="/assets/themes/tmp.css">
"#,
            false,
        )?;

        add_template(
            path,
            "error",
            "/error",
            "text/html",
            r#"
    <link rel="icon" type="image/svg+xml" href="/assets/favicon.svg">
    <link rel="stylesheet" href="/assets/themes/tmp.css">
"#,
            true,
        )?;
    }

    Ok(())
}
