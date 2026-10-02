// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use anyhow::bail;
use fs_err::File;
use ordinary_config::{
    AssetsConfig, DEFAULT_ALT_HTTP_PORT, DEFAULT_ALT_HTTPS_PORT, HttpConfig, HttpMethod, HttpRoute,
    LanguageToolchain, LogLevel, LoggingConfig, OrdinaryAppConfig, ParentHostConfig,
    ServerLoggingConfig,
};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use tracing::instrument;

const APP_GITIGNORE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/static/app/.gitignore"
));

const APP_README: &[u8] =
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/static/app/README.md"));

#[allow(clippy::too_many_lines)]
#[instrument(skip_all, err)]
pub fn new(path: Option<&Path>, domain: &str) -> anyhow::Result<()> {
    let path = if let Some(path) = path {
        path
    } else {
        Path::new(domain)
    };

    if path.join("ordinary.json").exists() {
        bail!("app already exists");
    }

    tracing::info!("creating app in {:?}", path);
    fs_err::create_dir_all(path)?;

    let mut hosts = BTreeMap::new();
    hosts.insert(
        "host.example.com".to_string(),
        ParentHostConfig {
            domain: domain.to_string(),
            http_port: Some(DEFAULT_ALT_HTTP_PORT),
            https_port: Some(DEFAULT_ALT_HTTPS_PORT),
            ..Default::default()
        },
    );

    let app_config = OrdinaryAppConfig {
        hosts,

        version: "0.1.0".into(),

        storage_size: Some(5_000_000),

        error: None,
        assets: Some(AssetsConfig {
            dir_path: Some("assets".to_string()),
            base_route: "/assets".to_string(),
            ..Default::default()
        }),

        logging: Some(LoggingConfig {
            server: Some(ServerLoggingConfig {
                level: Some(LogLevel::Info),
                stdio: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        }),

        ..Default::default()
    };

    fs_err::create_dir_all(path.join("assets"))?;

    let ordinary_json = serde_json::to_string_pretty(&app_config)?;

    let mut file = File::create(path.join("ordinary.json"))?;
    file.write_all(ordinary_json.as_bytes())?;
    file.flush()?;

    let mut file = File::create(path.join(".gitignore"))?;
    file.write_all(APP_GITIGNORE)?;
    file.flush()?;

    let mut file = File::create(path.join("README.md"))?;
    file.write_all(APP_README)?;
    file.flush()?;

    ordinary_function::modify::add(path, "echo", &LanguageToolchain::Rs)?;

    let mut app_config = OrdinaryAppConfig::get(path, None, false)?;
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
    app_config.write(path)?;

    Ok(())
}
