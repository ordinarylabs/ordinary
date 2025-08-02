use clap::{Parser, Subcommand};
use godfather::AdminClient;

use tracing_subscriber::fmt::format::FmtSpan;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use tikv_jemallocator::Jemalloc;

#[global_allocator]
static GLOBAL: Jemalloc = Jemalloc;

mod cmd;

#[derive(Parser)]
#[command(version, about, long_about = None)]
#[command(propagate_version = true)]
pub struct Cli {
    #[command(subcommand)]
    command: Commands,

    #[arg(long, default_value_t = false)]
    pretty: bool,
}

#[derive(Subcommand)]
pub enum Commands {
    /// create a new project
    New {
        /// project name
        name: String,
        /// project domain
        domain: String,
    },
    /// build a project
    Build {
        /// project path
        project: String,

        #[arg(short, long, default_value_t = false)]
        ignore_cache: bool,
    },
    /// run a standalone app
    Preview {
        /// project path
        project: String,

        /// run without HTTPS
        #[arg(short, long, default_value_t = false)]
        insecure: bool,
    },
    /// download the static template files
    Download {
        /// project path
        project: String,
        /// url for the application server
        url: String,
        /// destination for downloaded files
        dest: String,
    },

    /// log in as a user in the deployment environment
    Login {
        domain: String,

        username: String,
        password: String,
        mfa_code: String,

        /// used for self-signed localhost certs
        danger_accept_invalid_certs: Option<bool>,
    },
    /// log out of the deployment environment
    Logout { domain: String },

    /// user ops
    /// create, delete, list
    User {
        domain: String,

        #[command(subcommand)]
        command: UserSubcommands,
    },

    /// deploy an app config to a deployment server
    Deploy {
        /// deployment server domain
        domain: String,

        /// app dir
        app: String,

        /// used for self-signed localhost certs
        danger_accept_invalid_certs: Option<bool>,
    },
    /// redeploy a running app (typically used for config updates)
    Migrate { domain: String, app: String },

    /// list the apps you've been assigned to, running on a deployment server
    List { domain: String },
    /// bridge an app on this deployment server to an instance
    /// running on another deployment server.
    Bridge {
        domain: String,

        app: String,
        remote: String,
    },
    /// stop the running app's thread
    Kill { domain: String, app: String },
    /// erase all app data from the deployment server
    Erase { domain: String, app: String },

    /// install an action onto an app
    Install {
        domain: String,

        /// App path
        app: String,
        /// action name
        action: String,

        /// used for self-signed localhost certs
        danger_accept_invalid_certs: Option<bool>,
    },
    /// upload a template to an app
    Upload {
        /// deployment server
        domain: String,

        /// App path
        app: String,
        /// template name
        template: String,

        /// used for self-signed localhost certs
        danger_accept_invalid_certs: Option<bool>,
    },
    /// write an asset to an app
    Write {
        /// deployment server
        domain: String,

        /// App path
        app: String,
        /// Asset path relative to app
        asset: String,

        /// used for self-signed localhost certs
        danger_accept_invalid_certs: Option<bool>,
    },
    /// update the content
    Update {
        /// deployment server
        domain: String,

        /// App path
        app: String,

        /// used for self-signed localhost certs
        danger_accept_invalid_certs: Option<bool>,
    },
}

/// permission for app operations on the deployment server
#[derive(Clone)]
pub enum Permission {
    Admin,
    Write,
    Upload,
    Install,
    Add,
    Deploy,
    Bridge,
    Kill,
    Erase,
}

impl clap::ValueEnum for Permission {
    fn value_variants<'a>() -> &'a [Self] {
        &[
            Self::Admin,
            Self::Write,
            Self::Upload,
            Self::Install,
            Self::Add,
            Self::Deploy,
            Self::Bridge,
            Self::Kill,
            Self::Erase,
        ]
    }

    fn to_possible_value(&self) -> Option<clap::builder::PossibleValue> {
        match self {
            Self::Admin => Some(clap::builder::PossibleValue::new("admin")),
            Self::Write => Some(clap::builder::PossibleValue::new("write")),
            Self::Upload => Some(clap::builder::PossibleValue::new("upload")),
            Self::Install => Some(clap::builder::PossibleValue::new("install")),
            Self::Add => Some(clap::builder::PossibleValue::new("add")),
            Self::Deploy => Some(clap::builder::PossibleValue::new("deploy")),
            Self::Bridge => Some(clap::builder::PossibleValue::new("bridge")),
            Self::Kill => Some(clap::builder::PossibleValue::new("kill")),
            Self::Erase => Some(clap::builder::PossibleValue::new("erase")),
        }
    }
}

#[derive(Subcommand)]
pub enum UserSubcommands {
    /// list users
    List,
    /// create a user
    Create {
        app: String,
        username: String,
        password: String,
        permissions: Vec<Permission>,
    },
    /// delete a user
    Delete { app: String, username: String },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    let pretty_layer = if cli.pretty {
        Some(
            tracing_subscriber::fmt::layer()
                .pretty()
                .with_span_events(FmtSpan::CLOSE),
        )
    } else {
        None
    };

    let ugly_layer = if !cli.pretty {
        Some(
            tracing_subscriber::fmt::layer()
                .with_span_events(FmtSpan::CLOSE)
                .with_target(false)
                .compact(),
        )
    } else {
        None
    };

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                format!(
                    "cbwaw=debug,certifiably=debug,hammertime=debug,stewball=debug,stencilr=debug,ordinary=debug,skyhook=debug,startmeup=debug,tower_http=debug,axum::rejection=trace",
                )
                .into()
            }),
        )
        .with(pretty_layer)
        .with(ugly_layer)
        .init();

    match &cli.command {
        // commands for creating and running projects locally
        Commands::New { name, domain } => itsalive::project(name, domain)?,
        Commands::Build {
            project,
            ignore_cache,
        } => hammertime::build(project, *ignore_cache)?,
        Commands::Preview { project, insecure } => {
            if !*insecure {
                match rustls::crypto::aws_lc_rs::default_provider().install_default() {
                    Ok(_) => {}
                    Err(_self) => {
                        tracing::error!("failed to install default crypto provider for rustls");
                    }
                }
            }

            cmd::preview::preview(project, *insecure).await?
        }
        Commands::Download { project, url, dest } => moar::download(project, url, dest).await?,

        // commands for interacting with deployment server
        Commands::Login {
            domain,
            username,
            password,
            mfa_code,
            danger_accept_invalid_certs,
        } => {
            AdminClient::login(
                domain,
                username,
                password,
                mfa_code,
                *danger_accept_invalid_certs,
            )
            .await?;
        }
        Commands::Logout { domain: _ } => {}

        Commands::User { domain: _, command } => match command {
            UserSubcommands::List => {}
            UserSubcommands::Create {
                app: _,
                username: _,
                password: _,
                permissions: _,
            } => {}
            UserSubcommands::Delete {
                app: _,
                username: _,
            } => {}
        },

        Commands::Deploy {
            domain,
            app,
            danger_accept_invalid_certs,
        } => {
            let port = AdminClient::deploy(domain, app, *danger_accept_invalid_certs).await?;
            tracing::info!("running on port: {port}");
        }
        Commands::Migrate { domain: _, app: _ } => {}
        Commands::List { domain: _ } => {}
        Commands::Bridge {
            domain: _,
            app,
            remote,
        } => {
            tracing::info!("bridge {app} to {remote}");
        }
        Commands::Kill { domain: _, app } => {
            tracing::info!("kill {app}");
        }
        Commands::Erase { domain: _, app } => {
            tracing::info!("erase {app}");
        }
        Commands::Install {
            domain,
            app,
            action,
            danger_accept_invalid_certs,
        } => {
            AdminClient::install(domain, app, action, *danger_accept_invalid_certs).await?;
        }
        Commands::Upload {
            domain,
            app,
            template,
            danger_accept_invalid_certs,
        } => {
            AdminClient::upload(domain, app, template, *danger_accept_invalid_certs).await?;
        }
        Commands::Write {
            domain,
            app,
            asset,
            danger_accept_invalid_certs,
        } => {
            AdminClient::write(domain, app, asset, *danger_accept_invalid_certs).await?;
        }
        Commands::Update {
            domain,
            app,
            danger_accept_invalid_certs,
        } => {
            AdminClient::update(domain, app, *danger_accept_invalid_certs).await?;
        }
    };

    Ok(())
}
