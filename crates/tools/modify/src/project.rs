// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use anyhow::bail;
use fs_err::File;
use ordinary_config::{AssetsConfig, FunctionToolchain, HttpConfig, HttpMethod, HttpRoute, OrdinaryConfig, DEFAULT_ALT_HTTPS_PORT, DEFAULT_ALT_HTTP_PORT};
use std::io::Write;
use std::path::Path;
use tracing::instrument;

const GITIGNORE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/static/project/.gitignore"
));

const README: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/static/project/README.md"
));

#[allow(clippy::too_many_lines)]
#[instrument(skip_all, err)]
pub fn new(path: &str, domain: &str) -> anyhow::Result<()> {
    let path = Path::new(path).join(domain);

    if path.exists() {
        bail!("project already exists");
    }

    tracing::info!("creating project at {:?}", path);
    fs_err::create_dir_all(&path)?;

    let app_config = OrdinaryConfig {
        domain: domain.to_string(),

        version: "0.1.0".into(),
        contacts: Some(vec![]),

        storage_size: Some(5_000_000),

        port: Some(DEFAULT_ALT_HTTPS_PORT),
        redirect_port: Some(DEFAULT_ALT_HTTP_PORT),
        error: None,
        assets: Some(AssetsConfig {
            dir_path: Some("assets".to_string()),
            base_route: "/assets".to_string(),
            ..Default::default()
        }),

        ..Default::default()
    };

    let ordinary_json = serde_json::to_string_pretty(&app_config)?;

    let mut file = File::create(path.join("ordinary.json"))?;
    file.write_all(ordinary_json.as_bytes())?;
    file.flush()?;

    let mut file = File::create(path.join(".gitignore"))?;
    file.write_all(GITIGNORE)?;
    file.flush()?;

    let mut file = File::create(path.join("README.md"))?;
    file.write_all(README)?;
    file.flush()?;

    ordinary_function::modify::add(&path, "echo", &FunctionToolchain::Rs)?;

    let mut app_config = OrdinaryConfig::get(&path, false)?;
    app_config.http = Some(HttpConfig {
        routes: Some(vec![HttpRoute {
            function: "echo".into(),
            path: "/echo".into(),
            method: HttpMethod::POST,
            config: None,
            middlewares: None,
        }]),
        ..Default::default()
    });
    app_config.write(&path)?;

    Ok(())
}
