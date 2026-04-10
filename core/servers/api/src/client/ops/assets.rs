// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::client::{OrdinaryApiClient, compress_zstd, traverse};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use fs_err::read_to_string;
use ordinary_config::OrdinaryConfig;
use parking_lot::Mutex;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub async fn write(
    api_client: &OrdinaryApiClient<'_>,
    proj_path: &str,
    asset_path: &str,
) -> anyhow::Result<()> {
    let config = OrdinaryConfig::get(proj_path)?;

    if let Some(assets) = config.assets {
        let path = Path::new(proj_path).join(assets.dir_path).join(asset_path);

        if path.ends_with(".DS_Store") {
            tracing::warn!("ignoring .DS_Store");
            return Ok(());
        }

        let content = if assets.minify_css == Some(true)
            && path.extension() == Some(OsStr::new("css"))
            || assets.minify_js == Some(true) && path.extension() == Some(OsStr::new("js"))
        {
            let path = Path::new(proj_path)
                .join(".ordinary")
                .join("gen")
                .join("assets")
                .join(asset_path);
            fs_err::read(path)?
        } else {
            fs_err::read(&path)?
        };

        let access_token = api_client
            .get_access(None, api_client.correlation_id.map(|id| id.to_string()))
            .await?;

        tracing::info!(path = %path.display(), "writing...");

        let mut should_compress = true;

        if let Some(ext) = path.extension()
            && let Some(ext) = ext.to_str()
        {
            match ext {
                "otf" | "ttf" | "woff" | "woff2" | "png" | "apng" | "gif" | "jpg" | "jpeg"
                | "bmp" | "tif" | "tiff" | "webp" | "avif" | "ico" | "pdf" => {
                    should_compress = false;
                }
                _ => (),
            }
        }

        let mut request = api_client
            .client
            .put(format!("{}/v1/assets", api_client.addr))
            .query(&[("d", config.domain), ("p", asset_path.to_owned())])
            .header(
                "Authorization",
                format!("Bearer {}", b64.encode(access_token)),
            );

        if let Some(correlation_id) = api_client.correlation_id {
            request = request.header("x-correlation-id", correlation_id.to_string());
        }

        if should_compress {
            request = request
                .body(compress_zstd(&content[..])?)
                .header("Content-Encoding", "zstd");
        } else {
            request = request.body(content);
        }

        let status = request.send().await?.status();

        if status.is_success() {
            tracing::info!(path = %path.display(), "write complete.");
        } else {
            tracing::error!(%status, path = %path.display(), "failed to write.");
        }
    } else {
        tracing::warn!("no \"assets\" field in ordinary.json");
    }

    Ok(())
}

pub async fn write_all(api_client: &OrdinaryApiClient<'_>, proj_path: &str) -> anyhow::Result<()> {
    let config = OrdinaryConfig::get(proj_path)?;

    let paths: Arc<Mutex<Vec<(String, PathBuf)>>> = Arc::new(Mutex::new(vec![]));

    if let Some(assets) = config.assets {
        tracing::info!("gathering asset paths from {}...", assets.dir_path);

        let parent_path = Path::new(proj_path).join(assets.dir_path);

        traverse(&parent_path, &|entry| {
            if let Ok(path) = entry.path().strip_prefix(&parent_path) {
                // todo: check against all valid asset extensions
                if path.extension().is_some()
                    && let Some(path) = path.to_str()
                {
                    let paths = Arc::clone(&paths);
                    let mut paths = paths.lock();

                    if assets.minify_css == Some(true)
                        && entry.path().extension() == Some(OsStr::new("css"))
                        || assets.minify_js == Some(true)
                            && entry.path().extension() == Some(OsStr::new("js"))
                    {
                        let real_path = Path::new(proj_path)
                            .join(".ordinary")
                            .join("gen")
                            .join("assets")
                            .join(path);
                        paths.push((path.to_string(), real_path));
                    } else {
                        paths.push((path.to_string(), entry.path().clone()));
                    }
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

        for (path, file_path) in paths {
            if path.ends_with(".DS_Store") {
                tracing::warn!("ignoring .DS_Store");
                return Ok(());
            }

            tracing::info!(%path, "writing...");

            let content = fs_err::read(&file_path)?;

            let no_compress = if let Some(ext) = file_path.extension()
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
                .query(&[("d", config.domain.clone()), ("p", path.clone())])
                .header("x-correlation-id", correlation_id.clone())
                .header(
                    "Authorization",
                    format!("Bearer {}", b64.encode(&access_token)),
                );

            if no_compress {
                request = request.body(content);
            } else {
                request = request
                    .body(compress_zstd(&content[..])?)
                    .header("Content-Encoding", "zstd");
            }

            let status = request.send().await?.status();

            if status.is_success() {
                tracing::info!(%path, "write complete.");
            } else {
                tracing::error!(%status, %path, "failed to write.");
            }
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
