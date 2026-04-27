#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::missing_errors_doc)]

// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

#[allow(clippy::too_many_lines)]
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    #[cfg(feature = "docs")]
    {
        use clap::{CommandFactory, ValueEnum};

        let markdown: String = clap_markdown::help_markdown::<ordinary::Cli>();
        fs_err::write(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/cli-reference.md"),
            markdown,
        )?;

        let outdir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("generated");
        fs_err::create_dir_all(&outdir)?;

        let cmd = ordinary::Cli::command();
        clap_mangen::generate_to(cmd, &outdir)?;

        let mut cmd = ordinary::Cli::command();
        for &shell in clap_complete::Shell::value_variants() {
            clap_complete::generate_to(shell, &mut cmd, env!("CARGO_PKG_NAME"), &outdir)?;
        }
    }

    #[allow(clippy::redundant_closure)]
    #[cfg(not(feature = "docs"))]
    {
        use clap::{CommandFactory, Parser};
        use ordinary::Commands;
        use ordinary::{run, setup};

        clap_complete::CompleteEnv::with_factory(ordinary::Cli::command).complete();

        let cli = ordinary::Cli::parse();

        if tokio_rustls::rustls::crypto::ring::default_provider()
            .install_default()
            .is_err()
        {
            tracing::error!("failed to get rustls default provider");
        }

        if let Commands::Start {
            app_api,
            global_args,
        } = cli.commands
        {
            let cli = ordinaryd::Cli {
                commands: ordinaryd::Commands::App {
                    app_api,
                    project: cli
                        .project
                        .to_path_buf()
                        .to_str()
                        .expect("failed to convert to string")
                        .to_string(),
                    domain_override: None,
                },
                global_args,
            };

            let logs_dir = ordinaryd::setup(&cli)?;
            ordinaryd::run(&cli, &logs_dir.into_boxed_path()).await?;
        } else {
            setup(&cli)?;
            run(&cli).await?;
        }
    }

    Ok(())
}
