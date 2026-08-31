// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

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
    /// prune all assets on the server that are not known locally
    Prune,
    /// deletes assets on the server
    ///
    /// when no flags are passed, all assets are deleted.
    #[clap(visible_aliases(["del"]))]
    Delete {
        /// which items to skip when deleting all
        #[arg(long, value_delimiter = ',', num_args = 1..)]
        skip: Option<Vec<String>>,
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
                    client.assets_write(project, name).await?;
                } else {
                    client.assets_write_all(project).await?;
                }
            }
            Self::Prune => {
                client.assets_prune(project).await?;
            }
            Self::Delete { skip } => {
                client
                    .assets_delete_all(project, skip.clone().unwrap_or_default())
                    .await?;
            }
        }

        Ok(())
    }
}
