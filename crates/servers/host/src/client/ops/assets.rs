// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::client::{OrdinaryHostClient, compress_zstd, traverse};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use ordinary_config::{AssetsConfig, OrdinaryAppConfig};
use parking_lot::Mutex;

use anyhow::bail;
use hyper::header;
use ordinary_server_utils::X_CORRELATION_ID;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

fn get_post_process_path(
    proj_path: &str,
    asset_path: &str,
    assets: &AssetsConfig,
    path: &Path,
) -> anyhow::Result<PathBuf> {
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

        let Some(assets_dir_path) = &assets.dir_path else {
            bail!("assets.dir_path cannot be unset");
        };

        if use_gen_path {
            let gen_path = Path::new(proj_path)
                .join(".ordinary")
                .join("gen")
                .join(assets_dir_path)
                .join(asset_path);

            if gen_path.exists() {
                return Ok(gen_path);
            }
        }
    }

    Ok(path.into())
}

async fn make_write_req(
    host_client: &OrdinaryHostClient<'_>,
    config: &OrdinaryAppConfig,
    correlation_id: Option<String>,
    access_token: &[u8],
    real_path: &PathBuf,
    src_path: &Path,
) -> anyhow::Result<()> {
    if let Some(assets_config) = &config.assets {
        if src_path.ends_with(".DS_Store") {
            tracing::warn!("ignoring .DS_Store");
            return Ok(());
        }

        let Some(assets_dir_path) = &assets_config.dir_path else {
            bail!("assets.dir_path cannot be unset");
        };

        let path = get_remote_path(assets_dir_path, src_path)?;

        tracing::info!(path.local = %real_path.display(), path.remote = %path, "writing...");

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

        let host = host_client.host();

        let mut request = host_client
            .client
            .put(format!("{}/v1/app/assets", host_client.addr))
            .query(&[
                ("domain", config.domain(Some(host))?),
                ("path", path.clone()),
            ])
            .header(
                header::AUTHORIZATION,
                format!("Bearer {}", b64.encode(access_token)),
            );

        if let Some(correlation_id) = correlation_id {
            request = request.header(X_CORRELATION_ID, correlation_id);
        }

        if no_compress {
            request = request.body(content);
        } else {
            request = request
                .body(compress_zstd(&content[..])?)
                .header(header::CONTENT_ENCODING, "zstd");
        }

        let status = request.send().await?.status();

        let route = if assets_config.base_route == "/" {
            format!("/{path}")
        } else {
            format!("{}/{path}", assets_config.base_route)
        };

        if status.is_success() {
            tracing::info!(%route, "write complete.");
        } else {
            tracing::error!(%status, %route, "failed to write.");
        }
    }

    Ok(())
}

pub async fn write(
    host_client: &OrdinaryHostClient<'_>,
    proj_path: &str,
    asset_path: &str,
) -> anyhow::Result<()> {
    let host = host_client.host();
    let config = OrdinaryAppConfig::get(proj_path, Some(host), true)?;

    if let Some(assets) = &config.assets {
        let Some(assets_dir_path) = &assets.dir_path else {
            bail!("assets.dir_path cannot be unset");
        };

        let path = Path::new(proj_path).join(assets_dir_path).join(asset_path);

        if path.ends_with(".DS_Store") {
            tracing::warn!("ignoring .DS_Store");
            return Ok(());
        }

        let real_path = get_post_process_path(proj_path, asset_path, assets, &path)?;
        let correlation_id = host_client.correlation_id.map(|id| id.to_string());
        let access_token = host_client
            .host_get_access(None, correlation_id.clone())
            .await?;

        if let Err(err) = make_write_req(
            host_client,
            &config,
            correlation_id,
            &access_token,
            &real_path,
            &path,
        )
        .await
        {
            tracing::error!(%err, file = %file!(), line = %line!());
        }
    } else {
        tracing::warn!("no \"assets\" field in ordinary.json");
    }

    Ok(())
}

pub async fn write_all(
    host_client: &OrdinaryHostClient<'_>,
    proj_path: &str,
) -> anyhow::Result<()> {
    let host = host_client.host();
    let config = OrdinaryAppConfig::get(proj_path, Some(host), true)?;

    if let Some(assets) = &config.assets {
        let Some(assets_dir_path) = &assets.dir_path else {
            bail!("assets.dir_path cannot be unset");
        };

        tracing::info!("gathering asset paths from {}...", assets_dir_path);

        let parent_path = Path::new(proj_path).join(assets_dir_path);

        let paths = get_all_asset_paths(proj_path, assets, &parent_path)?;

        let correlation_id = host_client
            .correlation_id
            .unwrap_or(uuid::Uuid::new_v4())
            .to_string();

        let access_token = host_client
            .host_get_access(Some(30), Some(correlation_id.clone()))
            .await?;

        for (src_path, real_path) in paths {
            if let Err(err) = make_write_req(
                host_client,
                &config,
                Some(correlation_id.clone()),
                &access_token,
                &real_path,
                &src_path,
            )
            .await
            {
                tracing::error!(%err, file = %file!(), line = %line!());
            }
        }
    } else {
        tracing::warn!("no \"assets\" field in ordinary.json");
    }

    Ok(())
}

pub async fn prune(host_client: &OrdinaryHostClient<'_>, proj_path: &str) -> anyhow::Result<()> {
    let host = host_client.host();
    let config = OrdinaryAppConfig::get(proj_path, Some(host), true)?;

    if let Some(assets) = &config.assets {
        let Some(assets_dir_path) = &assets.dir_path else {
            bail!("assets.dir_path cannot be unset");
        };

        tracing::info!("gathering asset paths from {}...", assets_dir_path);

        let parent_path = Path::new(proj_path).join(assets_dir_path);
        let paths = get_all_asset_paths(proj_path, assets, &parent_path)?;

        let mut query = vec![("domain", config.domain(Some(host))?)];

        let mut skip_list = Vec::with_capacity(paths.len());

        for (src_path, _) in paths {
            let remote_path = get_remote_path(assets_dir_path, &src_path)?;
            query.push(("skip", remote_path.clone()));

            skip_list.push(remote_path);
        }

        #[cfg(tracing_unstable)]
        tracing::info!(preserving = tracing::field::valuable(&skip_list));
        #[cfg(not(tracing_unstable))]
        tracing::info!(preserving = tracing::field::debug(&skip_list));

        let correlation_id = host_client
            .correlation_id
            .unwrap_or(uuid::Uuid::new_v4())
            .to_string();

        let access_token = host_client
            .host_get_access(Some(30), Some(correlation_id.clone()))
            .await?;

        let request = host_client
            .client
            .delete(format!("{}/v1/app/assets", host_client.addr))
            .query(&query)
            .header(
                header::AUTHORIZATION,
                format!("Bearer {}", b64.encode(access_token)),
            )
            .header(X_CORRELATION_ID, correlation_id);

        let status = request.send().await?.status();

        if status.is_success() {
            tracing::info!("prune complete.");
        } else {
            tracing::error!(%status, "failed to prune.");
        }
    } else {
        tracing::warn!("no \"assets\" field in ordinary.json");
    }

    Ok(())
}

pub async fn delete_all(
    host_client: &OrdinaryHostClient<'_>,
    proj_path: &str,
    skip_list: Vec<String>,
) -> anyhow::Result<()> {
    let host = host_client.host();
    let config = OrdinaryAppConfig::get(proj_path, Some(host), true)?;

    if config.assets.is_some() {
        let mut query = vec![("domain", config.domain(Some(host))?)];

        for skip in skip_list {
            query.push(("skip", skip));
        }

        let correlation_id = host_client
            .correlation_id
            .unwrap_or(uuid::Uuid::new_v4())
            .to_string();

        let access_token = host_client
            .host_get_access(Some(30), Some(correlation_id.clone()))
            .await?;

        let request = host_client
            .client
            .delete(format!("{}/v1/app/assets", host_client.addr))
            .query(&query)
            .header(
                header::AUTHORIZATION,
                format!("Bearer {}", b64.encode(access_token)),
            )
            .header(X_CORRELATION_ID, correlation_id);

        let status = request.send().await?.status();

        if status.is_success() {
            tracing::info!("delete complete.");
        } else {
            tracing::error!(%status, "failed to delete.");
        }
    } else {
        tracing::warn!("no \"assets\" field in ordinary.json");
    }

    Ok(())
}

fn get_all_asset_paths(
    proj_path: &str,
    assets: &AssetsConfig,
    parent_path: &PathBuf,
) -> anyhow::Result<Vec<(PathBuf, PathBuf)>> {
    let paths: Arc<Mutex<Vec<(PathBuf, PathBuf)>>> = Arc::new(Mutex::new(vec![]));

    traverse(parent_path, &|entry| {
        if let Ok(path) = entry.path().strip_prefix(parent_path) {
            // todo: check against all valid asset extensions in limits
            if path.extension().is_some()
                && let Some(path_str) = path.to_str()
            {
                let paths = Arc::clone(&paths);
                let mut paths = paths.lock();

                if let Ok(real_path) =
                    get_post_process_path(proj_path, path_str, assets, &entry.path())
                {
                    paths.push((path.to_path_buf(), real_path));
                }
            }
        }
    })?;

    let paths = Arc::clone(&paths);
    let paths = paths.lock().clone();

    Ok(paths)
}

fn get_remote_path(assets_dir_path: &String, src_path: &Path) -> anyhow::Result<String> {
    let dir_path_components = Path::new(assets_dir_path)
        .components()
        .filter(|c| matches!(c, Component::Normal(_)))
        .collect::<Vec<_>>();
    let src_path_components = src_path
        .components()
        .filter(|c| matches!(c, Component::Normal(_)))
        .collect::<Vec<_>>();

    let mut path = String::new();
    let last = src_path_components.len() - 1;

    for (i, component) in src_path_components.iter().enumerate() {
        if let Some(dir_path_component) = dir_path_components.get(i)
            && dir_path_component == component
        {
            continue;
        }

        if let Component::Normal(str) = component
            && let Some(str) = str.to_str()
        {
            let escaped: String = url::form_urlencoded::byte_serialize(str.as_bytes()).collect();

            if str != escaped {
                bail!("path component '{str}' is not URL safe and has been skipped.");
            }

            if i == last {
                path = format!("{path}{str}");
            } else {
                path = format!("{path}{str}/");
            }
        }
    }

    Ok(path)
}
