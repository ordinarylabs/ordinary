// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use anyhow::bail;
use bytes::Bytes;
use ordinary_config::ArtifactLimits;
use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::fs::create_dir_all;
use tokio::io::AsyncWriteExt;
use tracing::Level;
use tracing::instrument;

#[derive(Debug)]
pub enum ArtifactKind<'a> {
    Function,
    Extension { registry: &'a str },
}

pub struct ArtifactStore {
    pub limits: ArtifactLimits,
    log_sizes: bool,

    functions_dir: Option<PathBuf>,
    extensions_dir: Option<PathBuf>,

    store_size: Arc<Mutex<u64>>,
}

impl ArtifactStore {
    pub async fn new(
        limits: ArtifactLimits,
        log_sizes: bool,
        functions_dir: Option<PathBuf>,
        extensions_dir: Option<PathBuf>,
    ) -> anyhow::Result<Self> {
        let mut store_size = 0;

        for dir in [&functions_dir, &extensions_dir].into_iter().flatten() {
            create_dir_all(&dir).await?;

            let mut read_dir = tokio::fs::read_dir(dir).await?;

            while let Some(entry) = read_dir.next_entry().await? {
                let path = entry.path();

                if path.extension().and_then(|e| e.to_str()) == Some("wasm")
                    && let Ok(metadata) = entry.metadata().await
                    && metadata.is_file()
                {
                    store_size += metadata.len();
                }
            }
        }

        Ok(Self {
            limits,
            log_sizes,

            functions_dir,
            extensions_dir,

            store_size: Arc::new(Mutex::new(store_size)),
        })
    }

    #[instrument(skip_all, err)]
    pub async fn put(
        &self,
        name: &str,
        kind: ArtifactKind<'_>,
        content: &[u8],
    ) -> anyhow::Result<()> {
        // sanitizes
        let Some(file_name) = Path::new(name).file_name() else {
            bail!("cannot get file name");
        };

        let size = content.len() as u64;

        if size > self.limits.max_artifact_size {
            bail!("exceeds max artifact size");
        }

        {
            let store_size = self.store_size.lock();

            if *store_size + size > self.limits.max_store_size {
                bail!("exceeds store size limit");
            }
        }

        let mut overwrite_size = 0;

        match kind {
            ArtifactKind::Function => {
                if let Some(function_dir) = &self.functions_dir {
                    let mut path = function_dir.join(file_name);
                    path.add_extension("wasm");

                    let existed = path.exists();

                    let mut file = tokio::fs::File::options()
                        .read(true)
                        .write(true)
                        .create(true)
                        .truncate(false)
                        .open(path)
                        .await?;

                    if existed {
                        overwrite_size = file.metadata().await?.len();
                    }

                    file.set_len(0).await?;

                    file.write_all(content).await?;
                    file.flush().await?;
                } else {
                    bail!("no function dir");
                }
            }
            ArtifactKind::Extension { registry } => {
                if let Some(extension_dir) = &self.extensions_dir {
                    let Some(registry) = Path::new(&registry).file_name() else {
                        bail!("cannot get registry name");
                    };

                    let registry_dir = extension_dir.join(registry);

                    if !registry_dir.exists() {
                        tokio::fs::create_dir_all(&registry_dir).await?;
                    }

                    let mut path = registry_dir.join(file_name);
                    path.add_extension("wasm");

                    let existed = path.exists();

                    let mut file = tokio::fs::File::options()
                        .read(true)
                        .write(true)
                        .create(true)
                        .truncate(false)
                        .open(path)
                        .await?;

                    if existed {
                        overwrite_size = file.metadata().await?.len();
                    }

                    file.set_len(0).await?;

                    file.write_all(content).await?;
                    file.flush().await?;
                } else {
                    bail!("no extension dir");
                }
            }
        }

        let mut store_size = self.store_size.lock();

        *store_size -= overwrite_size;
        *store_size += size;

        if self.log_sizes {
            tracing::info!(
                size.artifact = %bytesize::ByteSize(content.len() as u64).display().si_short(),
                size.store = %bytesize::ByteSize(*store_size).display().si_short(),
                "stored"
            );
        }

        Ok(())
    }

    #[instrument(skip_all, err(level = Level::WARN))]
    pub async fn get(&self, name: &str, kind: ArtifactKind<'_>) -> anyhow::Result<Bytes> {
        // sanitizes
        let Some(file_name) = Path::new(name).file_name() else {
            bail!("cannot get file name");
        };

        let result = match kind {
            ArtifactKind::Function => {
                if let Some(function_dir) = &self.functions_dir {
                    let mut path = function_dir.join(file_name);
                    path.add_extension("wasm");

                    tokio::fs::read(path).await?
                } else {
                    bail!("no function dir");
                }
            }
            ArtifactKind::Extension { registry } => {
                if let Some(extension_dir) = &self.extensions_dir {
                    let Some(registry) = Path::new(&registry).file_name() else {
                        bail!("cannot get registry name");
                    };

                    let registry_dir = extension_dir.join(registry);

                    let mut path = registry_dir.join(file_name);
                    path.add_extension("wasm");

                    tokio::fs::read(path).await?
                } else {
                    bail!("no extension dir");
                }
            }
        };

        Ok(Bytes::copy_from_slice(&result))
    }

    #[instrument(skip_all, err)]
    pub async fn delete(&self, name: &str, kind: ArtifactKind<'_>) -> anyhow::Result<()> {
        let Some(file_name) = Path::new(name).file_name() else {
            bail!("cannot get file name");
        };

        match kind {
            ArtifactKind::Function => {
                if let Some(function_dir) = &self.functions_dir {
                    let mut path = function_dir.join(file_name);
                    path.add_extension("wasm");

                    if !path.exists() {
                        bail!("function does not exist");
                    }

                    let file = tokio::fs::File::open(&path).await?;
                    let size = file.metadata().await?.len();

                    tokio::fs::remove_file(path).await?;

                    let mut store_size = self.store_size.lock();
                    *store_size -= size;

                    drop(store_size);
                } else {
                    bail!("no function dir");
                }
            }
            ArtifactKind::Extension { registry } => {
                if let Some(extension_dir) = &self.extensions_dir {
                    let Some(registry) = Path::new(&registry).file_name() else {
                        bail!("cannot get registry name");
                    };

                    let registry_dir = extension_dir.join(registry);

                    let mut path = registry_dir.join(file_name);
                    path.add_extension("wasm");

                    if !path.exists() {
                        bail!("extension does not exist");
                    }

                    let file = tokio::fs::File::open(&path).await?;
                    let size = file.metadata().await?.len();

                    tokio::fs::remove_file(path).await?;

                    let mut store_size = self.store_size.lock();
                    *store_size -= size;

                    drop(store_size);
                } else {
                    bail!("no extension dir");
                }
            }
        }

        Ok(())
    }
}
