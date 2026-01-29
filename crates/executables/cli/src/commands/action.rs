use crate::commands::account::get_current_account;
use clap::Subcommand;
use ordinary_admin::client::AdminClient;
use std::error::Error;

#[derive(Subcommand)]
pub enum Action {
    /// add a new action to the project
    Add {
        /// action name
        name: String,
        /// language the action runs
        lang: String,
        /// whether the action is transactional
        transactional: Option<bool>,
    },
    /// install actions to `ordinaryd` instance
    ///
    /// will install all when the `--name` flag is not passed.
    Install {
        /// name of a specific action to install (optional)
        #[arg(long, default_value_t = String::new())]
        name: String,
    },
}

impl Action {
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
            Self::Add {
                name,
                lang,
                transactional,
            } => {
                ordinary_modify::add_action(project, name, lang, (), (), (), transactional, ())?;
            }
            Self::Install { name } => {
                if name.is_empty() {
                    client.install_all(project).await?;
                } else {
                    client.install(project, name).await?;
                }
            }
        }

        Ok(())
    }
}
