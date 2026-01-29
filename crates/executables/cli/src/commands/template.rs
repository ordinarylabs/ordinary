use crate::commands::account::get_current_account;
use clap::Subcommand;
use ordinary_admin::client::AdminClient;
use std::error::Error;

#[derive(Subcommand)]
pub enum Template {
    /// add a new template to the project
    Add {
        /// template name
        name: String,
        /// HTTP route (must start with leading "/")
        route: String,
        /// MIME type for template output
        ///
        /// https://developer.mozilla.org/en-US/docs/Web/HTTP/Guides/MIME_types/Common_types
        mime: String,
    },
    /// upload templates to `ordinaryd` instance
    ///
    /// will upload all when the `--name` flag is not passed.
    Upload {
        /// name of a specific template to upload (optional)
        #[arg(long, default_value_t = String::new())]
        name: String,
    },
}

impl Template {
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
            Self::Add { name, route, mime } => {
                ordinary_modify::add_template(project, name, route, mime)?;
            }
            Self::Upload { name } => {
                if name.is_empty() {
                    client.upload_all(project).await?;
                } else {
                    client.upload(project, name).await?;
                }
            }
        }

        Ok(())
    }
}
