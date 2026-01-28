use crate::commands::account::Account;
use clap::{Parser, Subcommand};
use clap_verbosity_flag::Verbosity;
use ordinary_admin::client::AdminClient;
use serde_json::Value;
use std::error::Error;
use tracing::Level;
use tracing_subscriber::fmt::format::FmtSpan;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
// todo: basic command format
// todo: <tool> <noun> <verb> <item>
//
// todo: i.e
// todo: - `ordinary app create`
// todo: - `ordinary app deploy`
//
// todo: - `ordinary template create xyz`
// todo: - `ordinary template upload xyz`

mod commands;

#[derive(Parser)]
#[command(version, about, long_about = None)]
#[command(propagate_version = true)]
pub struct Cli {
    #[command(flatten)]
    verbosity: Verbosity,

    #[command(subcommand)]
    pub command: Commands,

    /// whether to pretty print events to stdio
    #[arg(long, default_value_t = false)]
    pub pretty: bool,

    /// DANGER: only use when working with self-signed localhost certs
    #[arg(long, default_value_t = false)]
    pub danger_accept_invalid_certs: bool,

    /// only necessary for localhost
    #[arg(long, default_value_t = String::new())]
    pub admin_domain: String,
}

#[derive(Subcommand)]
pub enum Commands {
    /// create a new project
    New {
        /// project path
        path: String,
        /// project domain
        domain: String,
    },
    /// build a project
    Build {
        /// project path
        project: String,

        /// rebuild whole project even if nothing has changed
        #[arg(short, long, default_value_t = false)]
        ignore_cache: bool,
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

    /// account management
    Account {
        #[command(subcommand)]
        account: Account,
    },

    /// add component
    Add {
        #[command(subcommand)]
        add_commands: AddCommands,
    },

    /// deploy an app config to an Ordinary Server
    Deploy {
        /// Ordinary Server domain
        domain: String,

        account: String,

        /// app dir
        app: String,

        /// for applications that need to consume stdio
        #[arg(long, default_value_t = false)]
        clean_port_to_stdio: bool,
    },
    /// patch an app config to an Ordinary Server
    Patch {
        /// Ordinary Server domain
        domain: String,

        account: String,

        /// app dir
        app: String,

        /// for applications that need to consume stdio
        #[arg(long, default_value_t = false)]
        clean_port_to_stdio: bool,
    },
    /// redeploy a running app (typically used for config updates)
    Migrate {
        domain: String,
        account: String,
        app: String,
    },

    /// bridge an app on this Ordinary Server to an instance
    /// running on another Ordinary Server.
    Bridge {
        domain: String,
        account: String,

        app: String,
        remote: String,
    },
    /// stop the running app's thread
    Kill {
        domain: String,
        account: String,
        app: String,
    },
    /// erase all app data from the Ordinary Server
    Erase {
        domain: String,
        account: String,
        app: String,
    },

    /// install an action onto an app
    Install {
        domain: String,
        account: String,

        /// App path
        app: String,
        /// action name
        action: String,
    },
    /// install all actions from local project onto an app
    InstallAll {
        domain: String,
        account: String,

        /// App path
        app: String,
    },
    /// upload a template to an app
    Upload {
        /// Ordinary Server
        domain: String,
        account: String,

        /// App path
        app: String,
        /// template name
        template: String,
    },
    /// upload all templates from local project to an app
    UploadAll {
        /// Ordinary Server
        domain: String,
        account: String,

        /// App path
        app: String,
    },
    /// write an asset to an app
    Write {
        /// Ordinary Server
        domain: String,
        account: String,

        /// App path
        app: String,

        /// Asset path relative to app
        asset: String,
    },
    /// write all assets from local to an app
    WriteAll {
        /// Ordinary Server
        domain: String,
        account: String,

        /// App path
        app: String,
    },
    /// update the content
    Update {
        /// Ordinary Server
        domain: String,
        account: String,

        /// App path
        app: String,
    },
    ListItems {
        /// Ordinary Server
        domain: String,
        account: String,

        /// App path
        app: String,

        #[arg(long)]
        /// Model idx
        model: u8,

        /// for applications that need to consume stdio
        #[arg(long, default_value_t = false)]
        clean_json_to_stdio: bool,
    },
    ListAppAccounts {
        /// Ordinary Server
        domain: String,
        account: String,

        /// App path
        app: String,

        /// for applications that need to consume stdio
        #[arg(long, default_value_t = false)]
        clean_json_to_stdio: bool,
    },
    AppLogs {
        /// Ordinary Server
        domain: String,
        account: String,

        /// App path
        app: String,

        #[arg(long)]
        /// query <https://quickwit.io/docs/reference/query-language>
        query: String,

        #[arg(long)]
        /// format
        format: String,

        #[arg(long)]
        /// limit
        limit: Option<usize>,

        /// for applications that need to consume stdio
        #[arg(long, default_value_t = false)]
        clean_json_to_stdio: bool,
    },

    /// list the admin accounts
    ListAdminAccounts {
        /// Ordinary server
        domain: String,
        account: String,

        /// App domain
        app_domain: String,

        /// for applications that need to consume stdio
        #[arg(long, default_value_t = false)]
        clean_json_to_stdio: bool,
    },
    /// delete an admin account
    DeleteAdminAccount {
        /// Ordinary server
        domain: String,
        account: String,

        /// App domain
        app_domain: String,

        /// Account name
        delete_account: String,

        /// for applications that need to consume stdio
        #[arg(long, default_value_t = false)]
        clean_json_to_stdio: bool,
    },

    /// list the apps running on an Ordinary Server
    RootListApps { domain: String },
    /// all Ordinary server logs
    RootLogs {
        /// Ordinary server
        domain: String,

        /// for applications that need to consume stdio
        #[arg(long, default_value_t = false)]
        clean_json_to_stdio: bool,
    },
}

#[derive(Subcommand)]
pub enum AddCommands {
    Action {
        project: String,
        name: String,
        lang: String,
        transactional: Option<bool>,
    },
    Template {
        project: String,
        name: String,
        route: String,
        mime: String,
    },
    Integration {
        project: String,
        name: String,
        endpoint: String,
        protocol: String,
    },
    ContentDef {
        project: String,
        name: String,
    },
    ContentObj {
        project: String,
        object_json: String,
    },
    Model {
        project: String,
        name: String,
        uuid_version: Option<String>,
    },
}

/// permission for app operations on the Ordinary Server
#[derive(Clone)]
pub enum Permission {
    /// all
    Admin,
    /// logs, list items, list accounts, list apps
    Read,
    /// write assets
    Write,
    /// update content
    Update,
    /// upload templates
    Upload,
    /// install actions
    Install,
    /// deploy, patch and migrate applications
    Deploy,
    /// bridge applications on two separate instances
    Bridge,
    /// kill application
    Kill,
    /// erase the application
    Erase,
}

impl Permission {
    pub fn as_u8(&self) -> u8 {
        match self {
            Self::Admin => 0,
            Self::Read => 1,
            Self::Write => 2,
            Self::Update => 3,
            Self::Upload => 4,
            Self::Install => 5,
            Self::Deploy => 6,
            Self::Bridge => 7,
            Self::Kill => 8,
            Self::Erase => 9,
        }
    }

    pub fn from_u8(n: u8) -> Permission {
        match n {
            0 => Self::Admin,
            1 => Self::Read,
            2 => Self::Write,
            3 => Self::Update,
            4 => Self::Upload,
            5 => Self::Install,
            6 => Self::Deploy,
            7 => Self::Bridge,
            8 => Self::Kill,
            9 => Self::Erase,
            _ => unreachable!(),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Read => "read",
            Self::Write => "write",
            Self::Update => "update",
            Self::Upload => "upload",
            Self::Install => "install",
            Self::Deploy => "deploy",
            Self::Bridge => "bridge",
            Self::Kill => "kill",
            Self::Erase => "erase",
        }
    }
}

impl clap::ValueEnum for Permission {
    fn value_variants<'a>() -> &'a [Self] {
        &[
            Self::Admin,
            Self::Read,
            Self::Write,
            Self::Update,
            Self::Upload,
            Self::Install,
            Self::Deploy,
            Self::Bridge,
            Self::Kill,
            Self::Erase,
        ]
    }

    fn to_possible_value(&self) -> Option<clap::builder::PossibleValue> {
        match self {
            Self::Admin => Some(clap::builder::PossibleValue::new("admin")),
            Self::Read => Some(clap::builder::PossibleValue::new("read")),
            Self::Write => Some(clap::builder::PossibleValue::new("write")),
            Self::Update => Some(clap::builder::PossibleValue::new("update")),
            Self::Upload => Some(clap::builder::PossibleValue::new("upload")),
            Self::Install => Some(clap::builder::PossibleValue::new("install")),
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
        account: String,
        password: String,
        permissions: Vec<Permission>,
    },
    /// delete a user
    Delete { app: String, account: String },
}

pub fn setup(cli: &Cli) -> Result<(), Box<dyn Error>> {
    let pretty_layer = if cli.pretty {
        Some(
            tracing_subscriber::fmt::layer()
                .pretty()
                .with_span_events(FmtSpan::CLOSE),
        )
    } else {
        None
    };

    let ugly_layer = if cli.pretty {
        None
    } else {
        Some(
            tracing_subscriber::fmt::layer()
                .with_span_events(FmtSpan::CLOSE)
                .with_target(false),
        )
    };

    let log_level_str = cli
        .verbosity
        .tracing_level()
        .unwrap_or(Level::INFO)
        .as_str()
        .to_ascii_lowercase();

    let directives = [
        ("itsalive", &log_level_str),         // studio
        ("hammertime", &log_level_str),       // utils
        ("krystalship", &log_level_str),      // studio
        ("hydrospanner", &log_level_str),     // utils
        ("certifiably", &log_level_str),      // certs
        ("cbwaw", &log_level_str),            // auth
        ("godfather", &log_level_str),        // admin
        ("skyhook", &log_level_str),          // app
        ("stencilr", &log_level_str),         // templates
        ("startmeup", &log_level_str),        // actions
        ("gobetween", &log_level_str),        // integrations
        ("stewball", &log_level_str),         // storage
        ("insightful", &log_level_str),       // storage
        ("tower_http", &log_level_str),       // http
        ("axum::rejection", &"trace".into()), // http
    ];

    let mut directives_string = format!("ordinaryd={}", &log_level_str);

    for (lib, lvl) in directives {
        directives_string = format!("{directives_string},{lib}={lvl}",);
    }

    if cli.verbosity.is_present() || cli.pretty {
        tracing_subscriber::registry()
            .with(
                tracing_subscriber::EnvFilter::try_from_default_env()
                    .unwrap_or_else(|_| directives_string.into()),
            )
            .with(pretty_layer)
            .with(ugly_layer)
            .init();
    }

    std::panic::set_hook(Box::new(|info| {
        if let Some(msg) = info.payload_as_str()
            && let Some(loc) = info.location()
        {
            tracing::error!(%loc, msg, "panic");
        } else if let Some(loc) = info.location() {
            tracing::error!(%loc, "panic");
        }
    }));

    Ok(())
}

pub async fn run(cli: &Cli) -> Result<(), Box<dyn Error>> {
    let admin_domain = if cli.admin_domain.contains('.') {
        Some(cli.admin_domain.as_str())
    } else {
        None
    };

    match &cli.command {
        Commands::Account { account } => {
            account
                .handle(admin_domain, cli.danger_accept_invalid_certs)
                .await?;
        }
        // commands for creating and modifying projects, locally
        Commands::New { path, domain } => ordinary_modify::create_project(path, domain)?,
        Commands::Add { add_commands } => match add_commands {
            AddCommands::Action {
                project,
                name,
                lang,
                transactional,
            } => {
                ordinary_modify::add_action(project, name, lang, (), (), (), transactional, ())?;
            }
            AddCommands::Template {
                project,
                name,
                route,
                mime,
            } => {
                ordinary_modify::add_template(project, name, route, mime)?;
            }
            AddCommands::Integration {
                project,
                name,
                endpoint,
                protocol,
            } => {
                ordinary_modify::add_integration(project, name, endpoint, protocol)?;
            }
            AddCommands::ContentDef { project, name } => {
                ordinary_modify::add_content_def(project, name)?;
            }
            AddCommands::ContentObj {
                project,
                object_json,
            } => {
                ordinary_modify::add_content_def(project, object_json)?;
            }
            AddCommands::Model {
                project,
                name,
                uuid_version,
            } => {
                ordinary_modify::add_model(project, name, uuid_version)?;
            }
        },
        Commands::Build {
            project,
            ignore_cache,
        } => ordinary_build::build(project, *ignore_cache)?,
        Commands::Download { project, url, dest } => {
            ordinary_download::download(project, url, dest).await?;
        }

        Commands::Deploy {
            domain,
            account,
            app,
            clean_port_to_stdio,
        } => {
            let client = AdminClient::new(
                domain,
                account,
                admin_domain,
                cli.danger_accept_invalid_certs,
            );

            let port = client.deploy(app).await?;

            if clean_port_to_stdio == &true {
                print!("{port}");
            } else {
                tracing::info!("running on port: {port}");
            }
        }
        Commands::Patch {
            domain,
            account,
            app,
            clean_port_to_stdio,
        } => {
            let client = AdminClient::new(
                domain,
                account,
                admin_domain,
                cli.danger_accept_invalid_certs,
            );

            let port = client.patch(app).await?;

            if clean_port_to_stdio == &true {
                print!("{port}");
            } else {
                tracing::info!("running on port: {port}");
            }
        }
        Commands::Migrate {
            domain: _,
            account: _,
            app: _,
        } => {
            println!("todo: migrate");
        }
        Commands::Bridge {
            domain: _,
            account: _,
            app,
            remote,
        } => {
            tracing::info!("bridge {app} to {remote}");
        }
        Commands::Kill {
            domain,
            account,
            app,
        } => {
            let client = AdminClient::new(
                domain,
                account,
                admin_domain,
                cli.danger_accept_invalid_certs,
            );

            client.kill(app).await?;
        }
        Commands::Erase {
            domain: _,
            account: _,
            app,
        } => {
            tracing::info!("erase {app}");
        }
        Commands::Install {
            domain,
            account,
            app,
            action,
        } => {
            let client = AdminClient::new(
                domain,
                account,
                admin_domain,
                cli.danger_accept_invalid_certs,
            );

            client.install(app, action).await?;
        }
        Commands::InstallAll {
            domain,
            account,
            app,
        } => {
            let client = AdminClient::new(
                domain,
                account,
                admin_domain,
                cli.danger_accept_invalid_certs,
            );

            client.install_all(app).await?;
        }
        Commands::Upload {
            domain,
            account,
            app,
            template,
        } => {
            let client = AdminClient::new(
                domain,
                account,
                admin_domain,
                cli.danger_accept_invalid_certs,
            );

            client.upload(app, template).await?;
        }
        Commands::UploadAll {
            domain,
            account,
            app,
        } => {
            let client = AdminClient::new(
                domain,
                account,
                admin_domain,
                cli.danger_accept_invalid_certs,
            );

            client.upload_all(app).await?;
        }
        Commands::Write {
            domain,
            account,
            app,
            asset,
        } => {
            let client = AdminClient::new(
                domain,
                account,
                admin_domain,
                cli.danger_accept_invalid_certs,
            );

            client.write(app, asset).await?;
        }
        Commands::WriteAll {
            domain,
            account,
            app,
        } => {
            let client = AdminClient::new(
                domain,
                account,
                admin_domain,
                cli.danger_accept_invalid_certs,
            );

            client.write_all(app).await?;
        }
        Commands::Update {
            domain,
            account,
            app,
        } => {
            let client = AdminClient::new(
                domain,
                account,
                admin_domain,
                cli.danger_accept_invalid_certs,
            );

            client.update(app).await?;
        }
        Commands::ListAppAccounts {
            domain,
            account,
            app,
            clean_json_to_stdio,
        } => {
            let client = AdminClient::new(
                domain,
                account,
                admin_domain,
                cli.danger_accept_invalid_certs,
            );

            let json = client.app_accounts_list(app).await?;

            if clean_json_to_stdio == &true {
                print!("{json}");
            } else {
                let accounts: Vec<Value> = serde_json::from_str(&json)?;

                for account in accounts {
                    tracing::info!(%account);
                }
            }
        }
        Commands::ListItems {
            domain,
            account,
            app,
            model,
            clean_json_to_stdio,
        } => {
            let client = AdminClient::new(
                domain,
                account,
                admin_domain,
                cli.danger_accept_invalid_certs,
            );

            let json = client.items_list(app, *model).await?;

            if clean_json_to_stdio == &true {
                print!("{json}");
            } else {
                let items: Vec<Value> = serde_json::from_str(&json)?;

                for item in items {
                    tracing::info!(%item);
                }
            }
        }
        Commands::AppLogs {
            domain,
            account,
            app,
            query,
            format,
            limit,
            clean_json_to_stdio,
        } => {
            let client = AdminClient::new(
                domain,
                account,
                admin_domain,
                cli.danger_accept_invalid_certs,
            );

            let res = client.app_logs(app, query, format, limit).await?;

            if matches!(format.as_str(), "all" | "top") {
                if clean_json_to_stdio == &true {
                    print!("{res}");
                } else {
                    match res {
                        Value::Array(lines) => {
                            for line in lines {
                                tracing::info!(%line);
                            }
                        }
                        _ => unreachable!(),
                    }
                }
            } else if clean_json_to_stdio == &true {
                print!("{res}");
            } else {
                match res {
                    Value::Number(count) => {
                        tracing::info!(count = %count);
                    }
                    _ => unreachable!(),
                }
            }
        }
        Commands::ListAdminAccounts { .. } => {
            println!("todo: list admin accounts");
        }
        Commands::DeleteAdminAccount { .. } => {
            println!("todo: delete admin account");
        }
        Commands::RootListApps { domain: _ } => {
            println!("todo: root list apps");
        }
        Commands::RootLogs { .. } => {
            println!("todo: root logs");
        }
    }

    Ok(())
}
