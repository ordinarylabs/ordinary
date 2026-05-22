// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use anyhow::bail;
use clap::Subcommand;
use ordinary_config::{
    AssetsConfig, CompressionAlgorithm, CompressionAlgorithms, HttpCache, HttpCacheControl,
    HttpCsp, OrdinaryConfig,
};
use std::io::Write;
use std::path::Path;

#[derive(Subcommand, Debug)]
pub enum Init {
    /// write assets to application running on `ordinaryd` instance
    Ssg {
        /// project domain
        domain: String,
        /// assets `dir_path`
        dir_path: String,
        /// if there are inline styles in the generated files
        #[arg(long, default_value_t = false)]
        inline_styles: bool,
        /// if there are inline scripts in the generated files
        #[arg(long, default_value_t = false)]
        inline_scripts: bool,
    },
}

impl Init {
    pub fn handle(&self, project: &str) -> anyhow::Result<()> {
        match self {
            Init::Ssg {
                domain,
                dir_path,
                inline_styles,
                inline_scripts,
            } => {
                let html_csp = if *inline_scripts || *inline_styles {
                    Some(HttpCsp {
                        script_src: if *inline_scripts {
                            Some("'self' 'unsafe-inline'".into())
                        } else {
                            None
                        },
                        style_src: if *inline_scripts {
                            Some("'self' 'unsafe-inline'".into())
                        } else {
                            None
                        },
                        ..Default::default()
                    })
                } else {
                    None
                };

                let config = OrdinaryConfig {
                    domain: domain.to_owned(),
                    version: "0.1.0".to_string(),
                    port: Some(4433),

                    assets: Some(AssetsConfig {
                        dir_path: Some(dir_path.to_owned()),
                        base_route: "/".to_string(),
                        append_index_html: Some(true),
                        html_csp,
                        http: Some(HttpCache {
                            cache_control: Some(HttpCacheControl {
                                max_age: Some(3600),
                                ..Default::default()
                            }),
                            expires: Some(3600),
                            ..Default::default()
                        }),
                        precompression: Some(CompressionAlgorithms(vec![
                            CompressionAlgorithm::All,
                        ])),
                        minify_html: Some(true),
                        ..Default::default()
                    }),
                    ..Default::default()
                };

                let oj_path = Path::new(project).join("ordinary.json");
                if oj_path.exists() {
                    bail!("ordinary.json already exists in the '{project}' directory")
                }

                let mut file = fs_err::File::create(oj_path)?;
                serde_json::to_writer_pretty(&mut file, &config)?;
                file.flush()?;
            }
        }

        Ok(())
    }
}
