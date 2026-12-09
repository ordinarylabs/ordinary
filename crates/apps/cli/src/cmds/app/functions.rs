// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::HostCallFlags;
use crate::cmds::accounts::get_current_account;
use anyhow::bail;
use clap::Subcommand;
use ordinary_config::{FfiVersion, LanguageToolchain, OrdinaryAppConfig};
use saferlmdb::Environment;
use std::env::home_dir;
use std::path::Path;
use std::sync::Arc;
use tracing::instrument;

#[derive(Subcommand, Debug)]
pub enum Functions {
    /// add a new function to your Ordinary application
    #[clap(visible_aliases(["create", "new"]))]
    Add {
        /// function name
        name: String,
        /// language the function runs
        #[arg(short, long, default_value = "rust")]
        toolchain: LanguageToolchain,
    },
    /// build just the functions
    ///
    /// Note: will load environment variables from `.env`
    Build {
        /// name of a specific function to build (optional).
        /// will install all when the `--name` flag is not passed.
        #[arg(short, long)]
        name: Option<String>,
        /// build functions without checking the cache
        #[arg(short, long, default_value_t = false)]
        force: bool,
    },
    /// removes a function to your Ordinary application
    ///
    /// deletes the `ref` config's parent dir and all of its contents.
    /// removes the `ref` entry from the `ordinary.json`.
    #[clap(visible_aliases(["rm", "del", "delete"]))]
    Remove {
        /// function name
        name: String,
    },
    /// upload functions to application running on `ordinaryd` instance
    Upload {
        #[command(flatten)]
        host: HostCallFlags,

        /// name of a specific function to upload (optional).
        /// will upload all when the `--name` flag is not passed.
        #[arg(short, long)]
        name: Option<String>,
    },
}

impl Functions {
    #[instrument(skip_all, name = "functions")]
    pub async fn handle(&self, project: &str, env: &Arc<Environment>) -> anyhow::Result<()> {
        match self {
            Self::Add { name, toolchain } => {
                ordinary_function::modify::add(Path::new(project), name, toolchain)?;
            }
            Self::Build { name, force } => {
                let env_file = Path::new(project).join(".env");
                if env_file.exists() {
                    dotenvy::from_path(env_file)?;
                }

                let config = OrdinaryAppConfig::get(project, None, true)?;
                config.validate(None)?;

                let extensions = config.host_extensions(
                    home_dir()
                        .expect("home dir doesn't exist")
                        .join(".ordinary"),
                );

                if let Some(name) = name {
                    if let Some(function_config) = config.functions.and_then(|functions| {
                        functions.iter().find_map(|a| {
                            if a.name_validated() == name {
                                Some(a.clone())
                            } else {
                                None
                            }
                        })
                    }) {
                        match function_config.ffi_validated().version {
                            FfiVersion::V1 => {
                                ordinary_function::build::v1::build(
                                    &function_config,
                                    Path::new(project),
                                    *force,
                                    &extensions,
                                )?;
                            }
                        }
                    } else {
                        bail!("function with name '{name}' doesn't exist");
                    }
                } else if let Some(function_configs) = &config.functions {
                    for function_config in function_configs {
                        match function_config.ffi_validated().version {
                            FfiVersion::V1 => {
                                ordinary_function::build::v1::build(
                                    function_config,
                                    Path::new(project),
                                    *force,
                                    &extensions,
                                )?;
                            }
                        }
                    }
                }
            }
            Self::Remove { name } => {
                ordinary_function::modify::remove(Path::new(project), name)?;
            }
            Self::Upload { name, host } => {
                let account = get_current_account(Some(host.insecure))?;
                let client = host.client(&account, env)?;

                if let Some(name) = name {
                    client.functions_upload(project, name).await?;
                } else {
                    client.functions_upload_all(project).await?;
                }
            }
        }

        Ok(())
    }
}
