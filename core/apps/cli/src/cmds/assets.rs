// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::cmds::accounts::get_current_account;
use clap::Subcommand;
use ordinary_api::client::OrdinaryApiClient;
use tracing::instrument;

#[derive(Subcommand, Debug)]
pub enum Assets {
    /// write assets to application running on `ordinaryd` instance
    Write {
        /// name of a specific asset to write (optional).
        /// will write all when the `--name` flag is not passed.
        #[arg(short, long)]
        name: Option<String>,
    },
}

impl Assets {
    #[instrument(skip_all, name = "assets")]
    pub async fn handle(
        &self,
        api_domain: Option<&str>,
        accept_invalid_certs: bool,
        project: &str,
        insecure: bool,
    ) -> anyhow::Result<()> {
        let account = get_current_account(insecure)?;
        let client = OrdinaryApiClient::new(
            &account.host,
            &account.name,
            api_domain,
            accept_invalid_certs,
            crate::USER_AGENT,
            false,
        )?;

        match self {
            Self::Write { name } => {
                if let Some(name) = name {
                    client.write(project, name).await?;
                } else {
                    client.write_all(project).await?;
                }
            }
        }

        Ok(())
    }
}
