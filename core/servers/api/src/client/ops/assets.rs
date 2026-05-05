// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::client::{OrdinaryApiClient, compress_zstd, traverse};
use anyhow::bail;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use fs_err::read_to_string;
use ordinary_config::{AssetsConfig, OrdinaryConfig};
use parking_lot::Mutex;

use std::path::{Path, PathBuf};
use std::sync::Arc;

fn get_post_process_path(
    proj_path: &str,
    asset_path: &str,
    assets: &AssetsConfig,
    path: &Path,
) -> PathBuf {
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        let use_gen_path = match ext {
            "css" => assets.minify_css == Some(true),
            "html" => assets.minify_html == Some(true),
            "js" => assets.minify_js == Some(true),
            "png" | "jpg" | "jpeg" | "tif" | "tiff" | "webp" | "avif" => {
                assets.preserve_exif != Some(true)
            }
            _ => false,
        };

        if use_gen_path {
            let gen_path = Path::new(proj_path)
                .join(".ordinary")
                .join("gen")
                .join(&assets.dir_path)
                .join(asset_path);

            if gen_path.exists() {
                return gen_path;
            }
        }
    }

    path.into()
}

async fn make_write_req(
    api_client: &OrdinaryApiClient<'_>,
    config: &OrdinaryConfig,
    correlation_id: Option<String>,
    access_token: &[u8],
    real_path: &PathBuf,
    src_path: &Path,
) -> anyhow::Result<()> {
    let Some(src_path) = src_path.to_str() else {
        bail!("failed to get str from src_path");
    };

    if src_path.ends_with(".DS_Store") {
        tracing::warn!("ignoring .DS_Store");
        return Ok(());
    }

    tracing::info!(path = %real_path.display(), "writing...");

    let content = fs_err::read(real_path)?;

    let no_compress = if let Some(ext) = real_path.extension()
        && let Some(ext) = ext.to_str()
    {
        matches!(
            ext,
            "otf"
                | "ttf"
                | "woff"
                | "woff2"
                | "png"
                | "apng"
                | "gif"
                | "jpg"
                | "jpeg"
                | "bmp"
                | "tif"
                | "tiff"
                | "webp"
                | "avif"
                | "ico"
                | "pdf"
        )
    } else {
        false
    };

    let mut request = api_client
        .client
        .put(format!("{}/v1/assets", api_client.addr))
        .query(&[("d", config.domain.as_str()), ("p", src_path)])
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(access_token)),
        );

    if let Some(correlation_id) = correlation_id {
        request = request.header("x-correlation-id", correlation_id);
    }

    if no_compress {
        request = request.body(content);
    } else {
        request = request
            .body(compress_zstd(&content[..])?)
            .header("Content-Encoding", "zstd");
    }

    let status = request.send().await?.status();

    if status.is_success() {
        tracing::info!(path = %src_path, "write complete.");
    } else {
        tracing::error!(%status, path = %src_path, "failed to write.");
    }

    Ok(())
}

pub async fn write(
    api_client: &OrdinaryApiClient<'_>,
    proj_path: &str,
    asset_path: &str,
) -> anyhow::Result<()> {
    let config = OrdinaryConfig::get(proj_path)?;

    if let Some(assets) = &config.assets {
        let path = Path::new(proj_path).join(&assets.dir_path).join(asset_path);

        if path.ends_with(".DS_Store") {
            tracing::warn!("ignoring .DS_Store");
            return Ok(());
        }

        let real_path = get_post_process_path(proj_path, asset_path, assets, &path);
        let correlation_id = api_client.correlation_id.map(|id| id.to_string());
        let access_token = api_client.get_access(None, correlation_id.clone()).await?;

        make_write_req(
            api_client,
            &config,
            correlation_id,
            &access_token,
            &real_path,
            &path,
        )
        .await?;
    } else {
        tracing::warn!("no \"assets\" field in ordinary.json");
    }

    Ok(())
}

pub async fn write_all(api_client: &OrdinaryApiClient<'_>, proj_path: &str) -> anyhow::Result<()> {
    let config = OrdinaryConfig::get(proj_path)?;
    let paths: Arc<Mutex<Vec<(PathBuf, PathBuf)>>> = Arc::new(Mutex::new(vec![]));

    if let Some(assets) = &config.assets {
        tracing::info!("gathering asset paths from {}...", assets.dir_path);

        let parent_path = Path::new(proj_path).join(&assets.dir_path);

        traverse(&parent_path, &|entry| {
            if let Ok(path) = entry.path().strip_prefix(&parent_path) {
                // todo: check against all valid asset extensions in limits
                if path.extension().is_some()
                    && let Some(path_str) = path.to_str()
                {
                    let paths = Arc::clone(&paths);
                    let mut paths = paths.lock();

                    let real_path =
                        get_post_process_path(proj_path, path_str, assets, &entry.path());
                    paths.push((path.to_path_buf(), real_path));
                }
            }
        })?;

        let correlation_id = api_client
            .correlation_id
            .unwrap_or(uuid::Uuid::new_v4())
            .to_string();

        let access_token = api_client
            .get_access(None, Some(correlation_id.clone()))
            .await?;

        let paths = Arc::clone(&paths);
        let paths = paths.lock().clone();

        for (src_path, real_path) in paths {
            make_write_req(
                api_client,
                &config,
                Some(correlation_id.clone()),
                &access_token,
                &real_path,
                &src_path,
            )
            .await?;
        }
    } else {
        tracing::warn!("no \"assets\" field in ordinary.json");
    }

    Ok(())
}

#[allow(clippy::too_many_lines)]
pub async fn write_frontend(
    api_client: &OrdinaryApiClient<'_>,
    proj_path: &str,
    config: &OrdinaryConfig,
    access_token: &Vec<u8>,
    correlation_id: &str,
) -> anyhow::Result<()> {
    if config.auth.is_some() || config.client_events == Some(true) {
        let core_js = read_to_string(Path::new(proj_path).join(".ordinary/gen/client/js/core.js"))?
            .replace("{{ version }}", &config.version)
            .as_bytes()
            .to_vec();

        tracing::info!("writing {}/js/core.js to assets...", &config.version);
        api_client
            .client
            .put(format!("{}/v1/assets", api_client.addr))
            .query(&[
                ("d", config.domain.clone()),
                ("p", format!("{}/js/core.js", &config.version)),
            ])
            .body(compress_zstd(&core_js[..])?)
            .header("x-correlation-id", correlation_id)
            .header("Content-Encoding", "zstd")
            .header(
                "Authorization",
                format!("Bearer {}", b64.encode(access_token)),
            )
            .send()
            .await?
            .bytes()
            .await?;
        tracing::info!("{}/js/core.js written to assets.", &config.version);
    }

    // todo: also check for Actions with Json triggered_by
    if config.auth.is_some() {
        let js_client_js =
            read_to_string(Path::new(proj_path).join(".ordinary/gen/client/js/client.js"))?
                .replace("{{ version }}", &config.version)
                .as_bytes()
                .to_vec();

        tracing::info!("writing {}/js/client.js to assets...", &config.version);
        api_client
            .client
            .put(format!("{}/v1/assets", api_client.addr))
            .query(&[
                ("d", config.domain.clone()),
                ("p", format!("{}/js/client.js", &config.version)),
            ])
            .body(compress_zstd(&js_client_js[..])?)
            .header("x-correlation-id", correlation_id)
            .header("Content-Encoding", "zstd")
            .header(
                "Authorization",
                format!("Bearer {}", b64.encode(access_token)),
            )
            .send()
            .await?
            .bytes()
            .await?;
        tracing::info!("{}/js/client.js written to assets.", &config.version);
    }

    if config.auth.is_some()
        || config.obfuscation == Some(true)
        || config.client_rendering == Some(true)
    {
        let client_js =
            read_to_string(Path::new(proj_path).join(".ordinary/gen/client/wasm/client.js"))?
                .replace("{{ version }}", &config.version)
                .as_bytes()
                .to_vec();
        let client_wasm =
            fs_err::read(Path::new(proj_path).join(".ordinary/gen/client/wasm/client_bg_opt.wasm"))
                .or_else(|_| {
                    fs_err::read(
                        Path::new(proj_path).join(".ordinary/gen/client/wasm/client_bg.wasm"),
                    )
                })?;

        tracing::info!("writing {}/wasm/client.js to assets...", &config.version);
        api_client
            .client
            .put(format!("{}/v1/assets", api_client.addr))
            .query(&[
                ("d", config.domain.clone()),
                ("p", format!("{}/wasm/client.js", &config.version)),
            ])
            .body(compress_zstd(&client_js[..])?)
            .header("x-correlation-id", correlation_id)
            .header("Content-Encoding", "zstd")
            .header(
                "Authorization",
                format!("Bearer {}", b64.encode(access_token)),
            )
            .send()
            .await?
            .bytes()
            .await?;
        tracing::info!("{}/wasm/client.js written to assets.", &config.version);

        tracing::info!(
            "writing {}/wasm/client_bg.wasm to assets...",
            &config.version
        );
        api_client
            .client
            .put(format!("{}/v1/assets", api_client.addr))
            .query(&[
                ("d", config.domain.clone()),
                ("p", format!("{}/wasm/client_bg.wasm", &config.version)),
            ])
            .body(compress_zstd(&client_wasm[..])?)
            .header("x-correlation-id", correlation_id)
            .header("Content-Encoding", "zstd")
            .header(
                "Authorization",
                format!("Bearer {}", b64.encode(access_token)),
            )
            .send()
            .await?
            .bytes()
            .await?;
        tracing::info!("{}/wasm/client_bg.wasm written to assets.", &config.version);
    }

    Ok(())
}
