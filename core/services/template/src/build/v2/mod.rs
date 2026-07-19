// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

mod bindgen;

use anyhow::bail;
pub use bindgen::{BINDGEN_CARGO_TOML, HOST_WIT, bindgen};
use fs_err::create_dir_all;
use hashbrown::HashMap;
use ordinary_build_utils::csp::save_inline_hashes;
use ordinary_build_utils::html;
use ordinary_config::{
    AuthConfig, BindgenLang, ContentDefinition, ErrorConfig, Global, ModelConfig, OrdinaryConfig,
    TemplateConfig,
};
use std::path::Path;

#[allow(clippy::missing_panics_doc)]
pub fn build(
    template_config: &TemplateConfig,
    project_dir: &Path,
    globals: Option<&Vec<Global>>,
    content_map: &HashMap<String, ContentDefinition>,
    model_map: &HashMap<String, ModelConfig>,
    error_config: Option<&ErrorConfig>,
    auth_config: Option<&AuthConfig>,
) -> anyhow::Result<()> {
    let (mut template_config, build_dir, template_path) =
        if let Some(reference) = &template_config.r#ref {
            let Some(reference_dir) = Path::new(reference).parent() else {
                bail!("no parent dir for reference on template '{reference}'");
            };

            let mut json_bytes = fs_err::read(reference)?;
            let template_config: TemplateConfig = simd_json::from_slice(json_bytes.as_mut_slice())?;

            (
                template_config.clone(),
                reference_dir,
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
                project_dir,
                project_dir.join(
                    template_config
                        .path
                        .as_ref()
                        .expect("template path not present"),
                ),
            )
        };

    template_config.load_managed();
    let template_name = template_config.name_validated();

    let ordinary_dir = build_dir.join(".ordinary");
    let template_dir = ordinary_dir.join(template_name);
    create_dir_all(&ordinary_dir)?;

    if let Some(bindgen_lang) = &template_config.bindgen {
        match bindgen_lang {
            BindgenLang::Rust => {
                tracing::info!("running Rust bindgen in {}", build_dir.display());

                let bindgen_dir = template_dir.join("bindgen");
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

                fs_err::write(template_dir.join("bindgen.wit"), bindgen_wit.as_bytes())?;
                fs_err::write(template_dir.join("host.wit"), HOST_WIT.as_bytes())?;
            }
        }
    }

    let mut template_string = fs_err::read_to_string(&template_path)?;

    if let Some(vars) = &template_config.variables {
        for var in vars {
            let env_var = std::env::var(var)?;

            // todo: switch to a regex that accommodates lack of or inconsistent spacing between braces and var name
            template_string = template_string.replace(&format!("{{{{ {var} }}}}"), &env_var);
        }
    }

    if template_config.minify == Some(true) {
        template_string = html::minify(&template_string)?;
    }

    let Some(template_file_name) = template_path.file_name() else {
        bail!("template does not have a file name");
    };

    fs_err::write(
        template_dir.join(template_file_name),
        template_string.as_bytes(),
    )?;

    save_inline_hashes(template_string, &ordinary_dir, template_name);

    if let Some(script) = &template_config.build {
        OrdinaryConfig::exec_script(build_dir, &None, "compile", "build", script)?;
    }

    Ok(())
}
