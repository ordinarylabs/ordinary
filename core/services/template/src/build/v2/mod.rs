// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

mod bindgen;

use crate::modify::{file_ext_from_mime, generate_component};
use anyhow::bail;
use base64::{Engine as B64Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
pub use bindgen::{BINDGEN_CARGO_TOML, HOST_WIT, bindgen};
use fs_err::create_dir_all;
use hashbrown::HashMap;
use ordinary_build_utils::csp::save_inline_hashes;
use ordinary_build_utils::html;
use ordinary_config::{
    AuthConfig, BindgenLang, ContentDefinition, ErrorConfig, Global, ModelConfig, TemplateConfig,
};
use std::fmt::{Display, Formatter};
use std::path::Path;

fn hash_to_b64(hash: &blake3::Hash) -> Vec<u8> {
    b64.encode(hash.as_bytes()).into_bytes()
}

fn should_build(
    dir: &Path,
    template_config: &TemplateConfig,
    template_str: &str,
    force: bool,
) -> anyhow::Result<bool> {
    let mut should_build = force;

    // todo: include configs for dependencies (i.e globals, content, models)
    let config_string = simd_json::to_string(template_config)?;
    let config_checksum = blake3::hash(config_string.as_bytes());
    let config_checksum = hash_to_b64(&config_checksum);
    let config_checksum_path = dir.join("template.config.checksum");

    if config_checksum_path.exists() {
        let prev_checksum = fs_err::read(&config_checksum_path)?;

        if prev_checksum != config_checksum {
            fs_err::write(config_checksum_path, config_checksum)?;

            tracing::info!("config has changed — rebuilding");
            should_build = true;
        }
    } else {
        fs_err::write(config_checksum_path, config_checksum)?;
        should_build = true;
    }

    let template_checksum = blake3::hash(template_str.as_bytes());
    let template_checksum = hash_to_b64(&template_checksum);
    let template_checksum_path = dir.join("template.checksum");

    if template_checksum_path.exists() {
        let prev_checksum = fs_err::read(&template_checksum_path)?;

        if prev_checksum != template_checksum {
            tracing::info!("template has changed — rebuilding");

            fs_err::write(template_checksum_path, template_checksum)?;
            should_build = true;
        }
    } else {
        fs_err::write(template_checksum_path, template_checksum)?;
        should_build = true;
    }

    Ok(should_build)
}

pub struct PercentageDisplay(pub f64);

impl Display for PercentageDisplay {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:.2}%", self.0)
    }
}

#[allow(
    clippy::missing_panics_doc,
    clippy::too_many_arguments,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::cast_precision_loss
)]
pub fn build(
    template_config: &TemplateConfig,
    project_dir: &Path,
    globals: Option<&Vec<Global>>,
    content_map: &HashMap<String, ContentDefinition>,
    model_map: &HashMap<String, ModelConfig>,
    error_config: Option<&ErrorConfig>,
    auth_config: Option<&AuthConfig>,
    force: bool,
) -> anyhow::Result<()> {
    let project_dir = project_dir.to_owned();

    let (mut template_config, build_dir, template_path) =
        if let Some(reference) = &template_config.r#ref {
            let reference_path = project_dir.join(reference);
            let Some(reference_dir) = reference_path.parent() else {
                bail!("no parent dir for reference on template '{reference}'");
            };

            let mut json_bytes = fs_err::read(&reference_path)?;
            let template_config: TemplateConfig = simd_json::from_slice(json_bytes.as_mut_slice())?;

            (
                template_config.clone(),
                reference_dir.to_owned(),
                reference_dir.join(
                    template_config
                        .path
                        .as_ref()
                        .expect("template path not present"),
                ),
            )
        } else {
            (
                template_config.clone(),
                project_dir.clone(),
                project_dir.join(
                    template_config
                        .path
                        .as_ref()
                        .expect("template path not present"),
                ),
            )
        };

    let name = template_config.name_validated().to_owned();

    let span = tracing::info_span!(
        "template",
        %name,
        idx = template_config.idx,
    );

    span.in_scope(|| {
        template_config.load_managed();

        let template_name = template_config.name_validated();

        let ordinary_dir = build_dir.join(".ordinary");
        let template_hidden_dir = ordinary_dir.join(template_name);
        create_dir_all(&template_hidden_dir)?;

        let mut template_string = fs_err::read_to_string(&template_path)?;

        if !should_build(
            &template_hidden_dir,
            &template_config,
            &template_string,
            force,
        )? {
            tracing::info!("no changes to config or template — using cached build");
            return Ok(());
        }

        if let Some(managed) = &template_config.managed {
            generate_component(
                &name,
                managed,
                false,
                &build_dir,
                &template_hidden_dir,
                file_ext_from_mime(template_config.mime_validated()),
            )?;
        }

        if let Some(bindgen_lang) = &template_config.bindgen {
            match bindgen_lang {
                BindgenLang::Rust => {
                    let span = tracing::info_span!("bindgen", lang = %"rust");

                    span.in_scope(|| {
                        let bindgen_dir = template_hidden_dir.join("bindgen");
                        create_dir_all(&bindgen_dir)?;

                        let (bindgen_rs, bindgen_wit) = bindgen(
                            &template_config,
                            content_map,
                            model_map,
                            globals,
                            error_config,
                            auth_config,
                        )?;

                        fs_err::write(bindgen_dir.join("bindgen.rs"), bindgen_rs.as_bytes())?;
                        fs_err::write(
                            bindgen_dir.join("Cargo.toml"),
                            BINDGEN_CARGO_TOML.as_bytes(),
                        )?;

                        fs_err::write(
                            template_hidden_dir.join("bindgen.wit"),
                            bindgen_wit.as_bytes(),
                        )?;
                        fs_err::write(template_hidden_dir.join("host.wit"), HOST_WIT.as_bytes())?;

                        anyhow::Ok(())
                    })?;
                }
            }
        }

        if let Some(vars) = &template_config.variables {
            for var in vars {
                let env_var = std::env::var(var)?;

                // todo: switch to a regex that accommodates lack of or inconsistent spacing between braces and var name
                template_string = template_string.replace(&format!("{{{{ {var} }}}}"), &env_var);
            }
        }

        let pre_minified_len = template_string.len();

        if template_config.minify == Some(true) {
            template_string = html::minify(&template_string)?;
        }

        let Some(template_file_name) = template_path.file_name() else {
            bail!("template does not have a file name");
        };

        fs_err::write(
            template_hidden_dir.join(template_file_name),
            template_string.as_bytes(),
        )?;

        let csp_hashes = save_inline_hashes(template_string.clone(), &ordinary_dir, template_name);

        if let Some(script) = &template_config.build {
            let span = tracing::info_span!("script");

            span.in_scope(|| {
                ordinary_config::exec_script(&build_dir, &None, script)?;

                anyhow::Ok(())
            })?;
        }

        let component_bytes = if let Some(bin_path) = &template_config.bin {
            fs_err::read(build_dir.join(bin_path))?
        } else {
            vec![]
        };

        let csp_str = csp_hashes.to_string();

        tracing::info!(
            size.bin = %bytesize::ByteSize(component_bytes.len() as u64)
                .display()
                .si(),
            size.source = %bytesize::ByteSize(pre_minified_len as u64)
                .display()
                .si(),
            size.minified = template_config.minify.is_some().then_some(display(bytesize::ByteSize(template_string.len() as u64)
                .display()
                .si())),
            size.reduction = template_config.minify.is_some().then_some(display(PercentageDisplay(((pre_minified_len as f64 - template_string.len() as f64)
                / pre_minified_len as f64)
                * 100.0))),
            csp = (!csp_str.is_empty()).then_some(display(csp_str)),
            "compiled"
        );

        Ok(())
    })
}
