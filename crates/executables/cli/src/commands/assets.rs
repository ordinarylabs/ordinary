use crate::commands::account::get_current_account;
use clap::Subcommand;
use ordinary_admin::client::AdminClient;
use std::error::Error;

#[derive(Subcommand)]
pub enum Assets {
    /// write assets to `ordinaryd` instance
    ///
    /// will install all when the `--name` flag is not passed.
    Write {
        /// name of a specific asset to write (optional)
        #[arg(long, default_value_t = String::new())]
        name: String,
    },
}

impl Assets {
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
            Self::Write { name } => {
                if name.is_empty() {
                    client.write_all(project).await?;
                } else {
                    client.write(project, name).await?;
                }
            }
        }

        Ok(())
    }
}
