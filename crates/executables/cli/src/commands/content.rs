use crate::commands::account::get_current_account;
use clap::Subcommand;
use ordinary_admin::client::AdminClient;
use std::error::Error;

#[derive(Subcommand)]
pub enum Content {
    /// definition management
    Definition {
        #[command(subcommand)]
        definition: Definition,
    },
    /// object management
    Object {
        #[command(subcommand)]
        object: Object,
    },
    /// update content to `ordinaryd` instance
    Update,
}

#[derive(Subcommand)]
pub enum Definition {
    Add { name: String },
}

#[derive(Subcommand)]
pub enum Object {
    Add { json: String },
}

impl Content {
    pub async fn handle(
        &self,
        host_domain: Option<&str>,
        accept_invalid_certs: bool,
        project: &str,
        insecure: bool,
    ) -> Result<(), Box<dyn Error>> {
        let account = get_current_account(insecure)?;
        let client = AdminClient::new(
            &account.host,
            &account.name,
            host_domain,
            accept_invalid_certs,
        );

        match self {
            Self::Definition { definition } => match definition {
                Definition::Add { name } => {
                    ordinary_modify::add_content_def(project, name)?;
                }
            },
            Self::Object { object } => match object {
                Object::Add { json } => {
                    ordinary_modify::add_content_def(project, json)?;
                }
            },
            Self::Update => {
                client.update(project).await?;
            }
        }

        Ok(())
    }
}
