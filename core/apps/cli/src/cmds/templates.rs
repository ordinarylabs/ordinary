// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::cmds::accounts::get_current_account;
use clap::Subcommand;
use ordinary_api::client::OrdinaryApiClient;

#[derive(Subcommand, Debug)]
pub enum Templates {
    /// add a new template to the Ordinary project
    Add {
        /// template name
        name: String,
        /// HTTP route (must start with leading "/")
        route: String,
        /// MIME type for template output:
        /// [reference](https://developer.mozilla.org/en-US/docs/Web/HTTP/Guides/MIME_types/Common_types)
        mime: String,
        /// whether the template is an error template
        #[arg(short, long)]
        error: Option<bool>,
    },
    /// upload templates to application running on `ordinaryd` instance
    Upload {
        /// name of a specific template to upload (optional).
        /// will upload all when the `--name` flag is not passed.
        #[arg(short, long)]
        name: Option<String>,
    },
}

impl Templates {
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
            Self::Add {
                name,
                route,
                mime,
                error,
            } => {
                ordinary_modify::add_template(
                    project,
                    name,
                    route,
                    mime,
                    "",
                    "",
                    "",
                    error.unwrap_or(false),
                    None,
                    None,
                )?;
            }
            Self::Upload { name } => {
                if let Some(name) = name {
                    client.upload(project, name).await?;
                } else {
                    client.upload_all(project).await?;
                }
            }
        }

        Ok(())
    }
}
