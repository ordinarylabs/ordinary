use crate::commands::account::get_current_account;
use clap::Subcommand;
use clio::ClioPath;
use ordinary_admin::client::AdminClient;
use std::error::Error;

#[derive(Subcommand)]
pub enum App {
    /// deploy a new application
    Deploy,
    /// push a configuration level change
    Patch,
    /// push a configuration change which will
    /// modify the shape of your data stores
    ///
    /// (i.e. a structural change to model or content definitions)
    Migrate,
    // /// request the current host "bridge" with an additional
    // /// `ordinaryd` instance, in order to run your application
    // /// across two hosts.
    // Bridge {
    //     /// url for another `ordinaryd` instance
    //     remote: String,
    // },
    /// kill a running instance of the application
    Kill,
    // /// fully erase all content of the application from the host
    // Erase,
    /// download an application as static files
    Download {
        /// url override. will use project domain by default
        #[arg(short, long, default_value_t = String::new())]
        url: String,
        /// where to store downloaded files
        #[arg(short, long, value_parser = clap::value_parser!(ClioPath).exists().is_dir(), default_value = "out")]
        out: ClioPath,
    },
}

impl App {
    pub async fn handle(
        &self,
        host_domain: Option<&str>,
        accept_invalid_certs: bool,
        project: &str,
    ) -> Result<(), Box<dyn Error>> {
        let account = get_current_account()?;
        let client = AdminClient::new(
            &account.host,
            &account.name,
            host_domain,
            accept_invalid_certs,
        );

        match self {
            Self::Deploy => {
                let port = client.deploy(project).await?;
                tracing::info!("running on port: {port}");
            }
            Self::Patch => {
                let port = client.patch(project).await?;
                tracing::info!("running on port: {port}");
            }
            Self::Migrate => {
                println!("todo: migrate");
            }
            // Self::Bridge { remote } => {
            //     tracing::info!("todo: bridge {project} to {remote}");
            // }
            Self::Kill => {
                client.kill(project).await?;
            }
            // Self::Erase => {
            //     tracing::info!("todo: erase {project}");
            // }
            Self::Download { url, out } => {
                let out = out.to_str().expect("failed to convert to string");

                if url.is_empty() {
                    ordinary_download::download(
                        project,
                        &format!("https://{}", account.project),
                        out,
                    )
                    .await?;
                } else {
                    ordinary_download::download(project, url, out).await?;
                }
            }
        }

        Ok(())
    }
}
