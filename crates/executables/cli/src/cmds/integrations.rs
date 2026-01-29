use crate::cmds::accounts::get_current_account;
use clap::Subcommand;
use ordinary_admin::client::AdminClient;
use std::error::Error;

#[derive(Clone)]
pub enum Protocol {
    Rest,
}

impl Protocol {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Rest => "REST",
        }
    }
}

impl clap::ValueEnum for Protocol {
    fn value_variants<'a>() -> &'a [Self] {
        &[Self::Rest]
    }

    fn to_possible_value(&self) -> Option<clap::builder::PossibleValue> {
        match self {
            Self::Rest => Some(clap::builder::PossibleValue::new("REST")),
        }
    }
}

#[derive(Subcommand)]
pub enum Integrations {
    /// add a new integration to your Ordinary project
    Add {
        /// name of the integration
        name: String,

        /// url endpoint for integration
        endpoint: String,

        /// protocol for the integration
        protocol: Protocol,
    },
}

impl Integrations {
    pub async fn handle(
        &self,
        host_domain: Option<&str>,
        accept_invalid_certs: bool,
        project: &str,
        insecure: bool,
    ) -> Result<(), Box<dyn Error>> {
        let account = get_current_account(insecure)?;
        let _client = AdminClient::new(
            &account.host,
            &account.name,
            host_domain,
            accept_invalid_certs,
        );

        match self {
            Self::Add {
                name,
                endpoint,
                protocol,
            } => {
                ordinary_modify::add_integration(project, name, endpoint, protocol.as_str())?;
            }
        }

        Ok(())
    }
}
