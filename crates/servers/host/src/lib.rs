#![cfg_attr(docsrs, feature(doc_cfg))]
#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(
    clippy::needless_for_each,
    clippy::missing_errors_doc,
    clippy::cast_precision_loss,
    clippy::match_wildcard_for_single_variants,
    clippy::similar_names
)]

// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use anyhow::bail;
use fs_err::DirEntry;
use ordinary_config::AssetsConfig;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use utoipa::ToSchema;

/// returns: `Vec<(asset_path, post_process_path)>`
pub fn get_all_asset_paths(
    proj_path: &str,
    assets: &AssetsConfig,
    parent_path: &PathBuf,
) -> anyhow::Result<Vec<(PathBuf, PathBuf)>> {
    let paths: Arc<Mutex<Vec<(PathBuf, PathBuf)>>> = Arc::new(Mutex::new(vec![]));

    traverse(parent_path, &|entry| {
        if let Ok(path) = entry.path().strip_prefix(parent_path) {
            if path.ends_with(".DS_Store") {
                tracing::warn!("ignoring .DS_Store");
            } else if path.extension().is_some()
                && let Some(path_str) = path.to_str()
            {
                // todo: check against all valid asset extensions in limits

                let paths = Arc::clone(&paths);
                let mut paths = paths.lock();

                if let Ok(real_path) =
                    get_post_process_asset_path(proj_path, path_str, assets, &entry.path())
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

fn get_post_process_asset_path(
    proj_path: &str,
    asset_path: &str,
    assets: &AssetsConfig,
    path: &Path,
) -> anyhow::Result<PathBuf> {
    if path.ends_with(".DS_Store") {
        bail!("ignoring .DS_Store");
    }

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

/// Client components for facilitating interaction with [`OrdinaryHostServer`]
#[cfg(feature = "client")]
pub mod client;

/// Server components for setting up an [`OrdinaryHostServer`]
#[cfg(feature = "server")]
pub mod server;

fn permissions_field(idx: u8) -> ordinary_types::Field {
    ordinary_types::Field {
        idx,
        name: "permissions".into(),
        kind: ordinary_types::Kind::List {
            kind: Box::new(ordinary_types::Kind::Enum {
                name: "permissions".into(),
                opts: vec![
                    ordinary_types::EnumOpt {
                        idx: 0,
                        name: "admin".into(),
                    },
                    ordinary_types::EnumOpt {
                        idx: 1,
                        name: "read".into(),
                    },
                    ordinary_types::EnumOpt {
                        idx: 2,
                        name: "write".into(),
                    },
                    ordinary_types::EnumOpt {
                        idx: 3,
                        name: "update".into(),
                    },
                    ordinary_types::EnumOpt {
                        idx: 4,
                        name: "upload".into(),
                    },
                    ordinary_types::EnumOpt {
                        idx: 5,
                        name: "install".into(),
                    },
                    ordinary_types::EnumOpt {
                        idx: 6,
                        name: "deploy".into(),
                    },
                    ordinary_types::EnumOpt {
                        idx: 7,
                        name: "bridge".into(),
                    },
                    ordinary_types::EnumOpt {
                        idx: 8,
                        name: "kill".into(),
                    },
                    ordinary_types::EnumOpt {
                        idx: 9,
                        name: "erase".into(),
                    },
                ],
            }),
        },
        ..Default::default()
    }
}

#[must_use]
pub fn host_invite_claims() -> Vec<ordinary_types::Field> {
    vec![
        ordinary_types::Field {
            idx: 1,
            name: "account".into(),
            kind: ordinary_types::Kind::String,
            ..Default::default()
        },
        ordinary_types::Field {
            idx: 2,
            name: "domain".into(),
            kind: ordinary_types::Kind::String,
            ..Default::default()
        },
        permissions_field(3),
    ]
}

#[must_use]
pub fn host_account_claims() -> Vec<ordinary_types::Field> {
    vec![
        ordinary_types::Field {
            idx: 1,
            name: "domain".into(),
            kind: ordinary_types::Kind::String,
            ..Default::default()
        },
        permissions_field(2),
    ]
}

#[derive(Serialize, Deserialize, ToSchema)]
pub struct HostInfo {
    pub system_cpu_count: usize,
    pub system_cpu_usage: String,

    pub system_memory_total: String,
    pub system_memory_used: String,
    pub system_memory_free: String,
    pub system_memory_available: String,

    pub process_cpu_usage: String,
    pub process_cpu_time: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub process_threads: Option<usize>,

    pub process_memory_real: String,
    pub process_memory_virtual: String,

    pub process_disk_read: String,
    pub process_disk_write: String,
}

#[derive(Serialize, Deserialize, ToSchema, Debug)]
pub struct PortsResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub ports: Option<BTreeMap<String, Vec<u16>>>,
}

pub fn traverse(dir: &Path, cb: &dyn Fn(&DirEntry)) -> std::io::Result<()> {
    if dir.is_dir() {
        for entry in fs_err::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                traverse(&path, cb)?;
            } else {
                cb(&entry);
            }
        }
    }
    Ok(())
}
