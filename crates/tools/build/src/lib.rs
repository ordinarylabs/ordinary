#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::missing_errors_doc, clippy::cast_precision_loss)]

// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

pub use ordinary_build_utils::csp::for_html;

use anyhow::bail;
use fs_err::{DirEntry, File, create_dir_all};
use std::env::home_dir;
use std::fmt::{Display, Formatter};
use std::{
    collections::BTreeMap,
    env::{current_dir, set_current_dir},
    io::Write,
    path::Path,
    process::Command,
};

pub struct PercentageDisplay(pub f64);

impl Display for PercentageDisplay {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:.2}%", self.0)
    }
}

use ordinary_build_utils::{css, html, js};
use ordinary_config::{FfiVersion, OrdinaryAppConfig, OrdinaryHostConfig};
use tracing::instrument;

#[allow(clippy::too_many_lines, clippy::missing_panics_doc)]
#[instrument(name = "build", skip_all, err)]
pub fn host(path: &str, force: bool) -> anyhow::Result<()> {
    tracing::info!("building...");

    let start_dir = current_dir()?;

    let path = Path::new(path);
    set_current_dir(path)?;
    let project_dir = current_dir()?;

    let config = OrdinaryHostConfig::get(".", true)?;
    config.validate()?;

    for extension_config in &config.extensions {
        match extension_config.ffi_validated().version {
            FfiVersion::V1 => {
                ordinary_extension::build::v1::build(extension_config, &project_dir, force)?;
            }
        }
    }

    set_current_dir(start_dir)?;

    Ok(())
}

#[allow(clippy::too_many_lines, clippy::missing_panics_doc)]
#[instrument(name = "build", skip_all, err)]
pub fn app(path: &str, force: bool) -> anyhow::Result<()> {
    tracing::info!("building...");

    let start_dir = current_dir()?;

    let path = Path::new(path);
    set_current_dir(path)?;
    let project_dir = current_dir()?;

    let config = OrdinaryAppConfig::get(".", None, true)?;
    config.validate(None)?;

    let bin_path = home_dir()
        .expect("home dir doesn't exist")
        .join(".ordinary")
        .join("bin");

    let exiftool_path = bin_path.join("exiftool").join("exiftool");

    if !exiftool_path.exists() && config.assets.is_some() {
        tracing::warn!(
            "exiftool not installed at {} (images won't be stripped prior to upload) - for install, run `ordinary doctor --fix exiftool`",
            exiftool_path.display()
        );
    }

    if let Some(lifecycle_config) = &config.lifecycle
        && let Some(before_all) = &lifecycle_config.before_all
    {
        OrdinaryAppConfig::exec_script(path, &None, "all", "before", before_all)?;
    }

    if let Some(lifecycle_config) = &config.lifecycle
        && let Some(lifecycle) = &lifecycle_config.build
        && let Some(before) = &lifecycle.before
    {
        OrdinaryAppConfig::exec_script(&project_dir, &None, "build", "before", before)?;
    }

    let config = OrdinaryAppConfig::get(".", None, true)?;
    config.validate(None)?;

    let gen_dir_path = project_dir.join(".ordinary").join("gen");
    create_dir_all(&gen_dir_path)?;

    let mut model_config_map = BTreeMap::new();

    if let Some(database_config) = &config.database {
        for model_config in &database_config.models {
            model_config_map.insert(model_config.name.clone(), model_config.clone());
        }
    }

    if let Some(function_configs) = &config.functions {
        let extensions = config.host_extensions(
            home_dir()
                .expect("home dir doesn't exist")
                .join(".ordinary"),
        );

        for function_config in function_configs {
            match function_config.ffi_validated().version {
                FfiVersion::V1 => {
                    ordinary_function::build::v1::build(
                        function_config,
                        &project_dir,
                        force,
                        &extensions,
                    )?;
                }
            }
        }
    }

    if let Some(assets) = config.assets
        && (assets.minify_css == Some(true)
            || assets.minify_js == Some(true)
            || assets.minify_html == Some(true)
            || assets.preserve_exif != Some(true))
    {
        let base_route = if assets.base_route == "/" {
            ""
        } else {
            assets.base_route.as_str()
        };

        let Some(assets_dir_path) = &assets.dir_path else {
            bail!("assets.dir_path cannot be unset");
        };

        let dir_path = Path::new(&assets_dir_path);
        let gen_path = Path::new(".ordinary").join("gen");

        if exiftool_path.exists() {
            let command = format!(
                "{} -r -all= {} -directory='{}/%d' --icc_profile:all",
                exiftool_path.display(),
                dir_path.display(),
                gen_path.display()
            );

            tracing::info!(cmd = %command, "exiftool");

            let opt_output = Command::new("sh").args(["-c", &command]).output()?;

            if opt_output.status.success() {
                tracing::info!(src = %dir_path.display(), dest = %gen_path.display(), "exiftool run");
            } else {
                let stderr = std::str::from_utf8(&opt_output.stderr)?.split('\n');

                for line in stderr {
                    if line.contains("already exists") {
                        if let Some(msg) = line.strip_prefix("Error: ") {
                            tracing::info!(%msg, "exiftool");
                        }
                    } else if !line.trim().is_empty() {
                        tracing::error!(stderr = %line, "exiftool");
                    }
                }
            }
        }

        let Some(assets_dir_path) = &assets.dir_path else {
            bail!("assets.dir_path cannot be unset");
        };

        let gen_path = gen_path.join(assets_dir_path);
        create_dir_all(&gen_path)?;

        traverse(dir_path, &|entry| {
            let path = entry.path();
            let path2 = entry.path();
            let rel_path = path2.strip_prefix(dir_path)?;

            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                if ext == "css" && assets.minify_css == Some(true) {
                    let file_str = fs_err::read_to_string(path)?;
                    let file_str_len = file_str.len();

                    if let Ok(minified) = css::minify(&file_str) {
                        let dest_path = gen_path.join(rel_path);
                        if let Some(parent) = gen_path.join(rel_path).parent() {
                            create_dir_all(parent)?;

                            let mut content_file = File::create(&dest_path)?;
                            content_file.write_all(minified.as_bytes())?;

                            tracing::info!(
                                path = %format!("{base_route}/{}", rel_path.display()),
                                ext = "css",
                                size.source = %bytesize::ByteSize(file_str_len as u64).display().si(),
                                size.minified = %bytesize::ByteSize(minified.len() as u64).display().si(),
                                size.reduction = %PercentageDisplay(((file_str_len as f64 - minified.len() as f64) / file_str_len as f64)
                                    * 100.0)
                                ,
                                "asset"
                            );
                        }
                    }
                } else if ext == "js" && assets.minify_js == Some(true) {
                    let file_str = fs_err::read_to_string(path)?;
                    let file_str_len = file_str.len();

                    if let Ok(minified) = js::minify(&file_str) {
                        let dest_path = gen_path.join(rel_path);
                        if let Some(parent) = gen_path.join(rel_path).parent() {
                            create_dir_all(parent)?;

                            let mut content_file = File::create(&dest_path)?;
                            content_file.write_all(minified.as_bytes())?;

                            tracing::info!(
                                path = %format!("{base_route}/{}", rel_path.display()),
                                ext= "js",
                                size.source = %bytesize::ByteSize(file_str_len as u64).display().si(),
                                size.minified = %bytesize::ByteSize(minified.len() as u64).display().si(),
                                size.reduction = %PercentageDisplay(((file_str_len as f64 - minified.len() as f64) / file_str_len as f64)
                                    * 100.0)
                                ,
                                "asset"
                            );
                        }
                    }
                } else if ext == "html" && assets.minify_html == Some(true) {
                    let file_str = fs_err::read_to_string(path)?;
                    let file_str_len = file_str.len();

                    if let Ok(minified) = html::minify(&file_str) {
                        let dest_path = gen_path.join(rel_path);
                        if let Some(parent) = gen_path.join(rel_path).parent() {
                            create_dir_all(parent)?;

                            let mut content_file = File::create(&dest_path)?;
                            content_file.write_all(minified.as_bytes())?;

                            tracing::info!(
                                path = %format!("{base_route}/{}", rel_path.display()),
                                ext= "html",
                                size.source = %bytesize::ByteSize(file_str_len as u64).display().si(),
                                size.minified = %bytesize::ByteSize(minified.len() as u64).display().si(),
                                size.reduction = %PercentageDisplay(((file_str_len as f64 - minified.len() as f64) / file_str_len as f64)
                                    * 100.0)
                                ,
                                "asset"
                            );
                        }
                    }
                }
            }
            Ok(())
        })?;
    }

    if let Some(lifecycle_config) = &config.lifecycle
        && let Some(lifecycle) = &lifecycle_config.build
        && let Some(after) = &lifecycle.after
    {
        OrdinaryAppConfig::exec_script(&project_dir, &None, "build", "after", after)?;
    }

    set_current_dir(start_dir)?;

    Ok(())
}

#[allow(clippy::type_complexity)]
pub fn traverse(dir: &Path, cb: &dyn Fn(&DirEntry) -> anyhow::Result<()>) -> anyhow::Result<()> {
    if dir.is_dir() {
        for entry in fs_err::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                traverse(&path, cb)?;
            } else {
                cb(&entry)?;
            }
        }
    }
    Ok(())
}
