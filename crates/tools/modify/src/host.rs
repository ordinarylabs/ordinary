// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use anyhow::bail;
use ordinary_config::{
    DEFAULT_ALT_HTTP_PORT, DEFAULT_ALT_HTTPS_PORT, HOST_CONFIG_FILENAME, OrdinaryHostConfig,
};
use std::path::Path;
use tracing::instrument;

const HOST_GITIGNORE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/static/host/.gitignore"
));

const HOST_README: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/static/host/README.md"
));

#[instrument(skip_all, err)]
pub fn new(path: Option<&Path>, domain: &str) -> anyhow::Result<()> {
    let path = if let Some(path) = path {
        path
    } else {
        Path::new(domain)
    };

    let ordinaryd_json_path = path.join(HOST_CONFIG_FILENAME);

    if ordinaryd_json_path.exists() {
        bail!("host already exists");
    }

    tracing::info!("creating host in {:?}", path);
    fs_err::create_dir_all(path)?;

    let host_config = OrdinaryHostConfig {
        domain: domain.to_string(),
        https_port: Some(DEFAULT_ALT_HTTPS_PORT),
        http_port: Some(DEFAULT_ALT_HTTP_PORT),
        console: true,
        extensions: vec![],
        ..Default::default()
    };

    let ordinaryd_json = serde_json::to_string_pretty(&host_config)?;
    fs_err::write(ordinaryd_json_path, ordinaryd_json.as_bytes())?;

    fs_err::write(path.join(".gitignore"), HOST_GITIGNORE)?;
    fs_err::write(path.join("README.md"), HOST_README)?;

    Ok(())
}
