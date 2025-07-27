use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::process::Command;

use clap::{Parser, Subcommand};
use godfather::{Admin, AdminClient};
use qrcodegen::{QrCode, QrCodeEcc};

use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

mod cmd;

#[derive(Parser)]
#[command(version, about, long_about = None)]
#[command(propagate_version = true)]
pub struct Cli {
    #[command(subcommand)]
    command: Commands,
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
    },
    /// run a standalone app
    Preview {
        /// project path
        project: String,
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

    /// initialize a deployment environment
    Init {
        /// path where the environment should be created
        environment: String,
        port: String,
        /// admin password
        password: String,
    },
    /// start a fully fledged deployment environment
    Start {
        /// environment path
        environment: String,

        /// whether to start with HTTPS or HTTP
        secure: bool,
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
    List,
    /// create a user
    Create {
        username: String,
        password: String,
    },
    /// add a user to an app
    Add {
        app: String,
        username: String,
    },
    /// assign a user a permission for an app
    Assign {
        app: String,
        username: String,
        permission: Permission,
    },
    /// remove a user's permission for an app
    Remove {
        app: String,
        username: String,
        permission: Permission,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                format!(
                    "hammertime=debug,stewball=debug,stencilr=debug,ordinary=debug,skyhook=debug,startmeup=debug,tower_http=debug,axum::rejection=trace",
                )
                .into()
            }),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    match rustls::crypto::aws_lc_rs::default_provider().install_default() {
        Ok(_) => {}
        Err(_self) => {
            tracing::error!("failed to install default crypto provider for rustls");
        }
    }

    let cli = Cli::parse();

    match &cli.command {
        // commands for creating and running projects locally
        Commands::New { name, domain } => itsalive::project(name, domain)?,
        Commands::Build { project } => hammertime::build(project)?,
        Commands::Preview { project } => cmd::preview::preview(project).await?,
        Commands::Download { project, url, dest } => morrr::download(project, url, dest).await?,

        // operations for setting up a deployment server
        Commands::Init {
            environment,
            port,
            password,
        } => {
            let (mfa_url, _) = Admin::init(environment, port, password)?;

            // taken from QR code demo on qrcodegen repo https://github.com/nayuki/QR-Code-generator/blob/2c9044de6b049ca25cb3cd1649ed7e27aa055138/rust/examples/qrcodegen-demo.rs#L196
            let qr: QrCode = QrCode::encode_text(&mfa_url, QrCodeEcc::Medium)?;
            let border: i32 = 4;
            for y in -border..qr.size() + border {
                for x in -border..qr.size() + border {
                    let c: char = if qr.get_module(x, y) { '█' } else { ' ' };
                    print!("{0}{0}", c);
                }
                println!();
            }
            println!("{}", mfa_url);
        }
        Commands::Start {
            environment,
            secure,
        } => {
            let admin = Admin::new(environment)?;

            if *secure {
                let cert_dir_path = Path::new("./.ordinary/environments")
                    .join(environment)
                    .join("certs");

                std::fs::create_dir_all(&cert_dir_path)?;
                let curr_dir = std::env::current_dir()?;
                std::env::set_current_dir(&cert_dir_path)?;

                // todo: check for existing cert and only generate new if expired
                // ?? will need to have real cert management likely using https://crates.io/crates/instant-acme
                let mut config = File::create("config")?;
                config.write_all(
                    b"[dn]
    CN=localhost
    [req]
    distinguished_name = dn
    [EXT]
    subjectAltName=DNS:localhost
    keyUsage=digitalSignature
    extendedKeyUsage=serverAuth",
                )?;

                let output = Command::new("openssl")
                    .args([
                        "req",
                        "-x509",
                        "-out",
                        "localhost.crt",
                        "-keyout",
                        "localhost.key",
                        "-newkey",
                        "rsa:2048",
                        "-nodes",
                        "-sha256",
                        "-subj",
                        "/CN=localhost",
                        "-extensions",
                        "EXT",
                        "-config",
                        "./config",
                    ])
                    .output()?;

                if !output.status.success() {
                    tracing::error!(
                        "failed to generate openssl certs for preview on localhost: {}",
                        String::from_utf8_lossy(&output.stderr)
                    );
                } else {
                    tracing::info!("open ssl certs successfully generated!")
                }

                std::env::set_current_dir(curr_dir)?;

                admin
                    .start(godfather::SecurityMode::Secure(
                        cert_dir_path.join("localhost.key"),
                        cert_dir_path.join("localhost.crt"),
                    ))
                    .await?;
            } else {
                admin
                    .start::<&str>(godfather::SecurityMode::Insecure)
                    .await?;
            }
        }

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
                username: _,
                password: _,
            } => {}
            UserSubcommands::Add {
                username: _,
                app: _,
            } => {}
            UserSubcommands::Assign {
                app: _,
                username: _,
                permission: _,
            } => {}
            UserSubcommands::Remove {
                app: _,
                username: _,
                permission: _,
            } => {}
        },

        Commands::Deploy {
            domain,
            app,
            danger_accept_invalid_certs,
        } => {
            let port = AdminClient::deploy(domain, app, *danger_accept_invalid_certs).await?;
            println!("running on port: {port}");
        }
        Commands::Migrate { domain: _, app: _ } => {}
        Commands::List { domain: _ } => {}
        Commands::Bridge {
            domain: _,
            app,
            remote,
        } => {
            println!("bridge {app} to {remote}");
        }
        Commands::Kill { domain: _, app } => {
            println!("kill {app}");
        }
        Commands::Erase { domain: _, app } => {
            println!("erase {app}");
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
