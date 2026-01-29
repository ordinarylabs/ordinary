use clap::{Args, Parser, Subcommand};
use clap_verbosity_flag::Verbosity;
use clio::ClioPath;
use std::error::Error;
use tracing::Level;
use tracing_subscriber::fmt::format::FmtSpan;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

mod commands;
mod permission;

use permission::Permission;

use commands::{
    account::Account, action::Action, app::App, assets::Assets, content::Content,
    integration::Integration, model::Model, template::Template,
};

pub(crate) fn add_http(domain: &str, insecure: bool) -> String {
    if insecure {
        format!("http://{}", domain)
    } else {
        format!("https://{}", domain)
    }
}

#[derive(Debug, Args)]
pub struct Globals {
    /// whether to pretty print events to stdio
    #[arg(long, short, default_value_t = false)]
    pub pretty: bool,

    /// project path
    #[arg(long, value_parser = clap::value_parser!(ClioPath).exists().is_dir(), default_value = ".")]
    pub project: ClioPath,

    /// should only be necessary for localhost
    #[arg(long, default_value_t = String::new())]
    pub host_domain: String,

    /// should only be used with localhost
    #[arg(long, default_value_t = false)]
    pub insecure: bool,

    /// DANGER: only use when working with self-signed localhost certs
    #[arg(long, default_value_t = false)]
    pub danger_accept_invalid_certs: bool,
}

#[derive(Parser)]
#[command(version, about, long_about = None)]
#[command(propagate_version = true)]
pub struct Cli {
    #[command(flatten)]
    pub verbosity: Verbosity,

    #[command(flatten)]
    pub globals: Globals,

    #[command(subcommand)]
    pub command: Commands,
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
    /// build your project
    Build {
        /// project path
        project: String,

        /// rebuild whole project even if nothing has changed
        #[arg(short, long, default_value_t = false)]
        ignore_cache: bool,
    },

    /// manage templates
    Template {
        #[command(subcommand)]
        template: Template,
    },
    /// manage content
    Content {
        #[command(subcommand)]
        content: Content,
    },
    /// manage assets
    Assets {
        #[command(subcommand)]
        assets: Assets,
    },

    /// manage models
    Model {
        #[command(subcommand)]
        model: Model,
    },
    /// manage actions
    Action {
        #[command(subcommand)]
        action: Action,
    },
    /// manage integrations
    Integration {
        #[command(subcommand)]
        integration: Integration,
    },

    /// manage accounts
    Account {
        #[command(subcommand)]
        account: Account,
    },
    /// manage applications
    App {
        #[command(subcommand)]
        app: App,
    },
    // /// list the admin accounts
    // ListAdminAccounts {
    //     /// Ordinary server
    //     domain: String,
    //     account: String,
    //
    //     /// App domain
    //     app_domain: String,
    //
    //     /// for applications that need to consume stdio
    //     #[arg(long, default_value_t = false)]
    //     clean_json_to_stdio: bool,
    // },
    // /// delete an admin account
    // DeleteAdminAccount {
    //     /// Ordinary server
    //     domain: String,
    //     account: String,
    //
    //     /// App domain
    //     app_domain: String,
    //
    //     /// Account name
    //     delete_account: String,
    //
    //     /// for applications that need to consume stdio
    //     #[arg(long, default_value_t = false)]
    //     clean_json_to_stdio: bool,
    // },
    //
    // /// list the apps running on an Ordinary Server
    // RootListApps { domain: String },
    // /// all Ordinary server logs
    // RootLogs {
    //     /// Ordinary server
    //     domain: String,
    //
    //     /// for applications that need to consume stdio
    //     #[arg(long, default_value_t = false)]
    //     clean_json_to_stdio: bool,
    // },
}

pub fn setup(cli: &Cli) -> Result<(), Box<dyn Error>> {
    let pretty_layer = if cli.globals.pretty {
        Some(
            tracing_subscriber::fmt::layer()
                .pretty()
                .with_span_events(FmtSpan::CLOSE),
        )
    } else {
        None
    };

    let ugly_layer = if cli.globals.pretty {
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
        ("ordinaryd", &log_level_str),        // studio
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

    let mut directives_string = format!("ordinary={}", &log_level_str);

    for (lib, lvl) in directives {
        directives_string = format!("{directives_string},{lib}={lvl}",);
    }

    if cli.verbosity.is_present() || cli.globals.pretty {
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
    let host_domain = if cli.globals.host_domain.contains('.') {
        Some(cli.globals.host_domain.as_str())
    } else {
        None
    };

    let project = cli
        .globals
        .project
        .to_str()
        .expect("failed to get string from path");

    match &cli.command {
        Commands::New { path, domain } => ordinary_modify::create_project(path, domain)?,
        Commands::Build {
            project,
            ignore_cache,
        } => ordinary_build::build(project, *ignore_cache)?,
        Commands::Template { template } => {
            template
                .handle(
                    host_domain,
                    cli.globals.danger_accept_invalid_certs,
                    project,
                    cli.globals.insecure,
                )
                .await?
        }
        Commands::Content { content } => {
            content
                .handle(
                    host_domain,
                    cli.globals.danger_accept_invalid_certs,
                    project,
                    cli.globals.insecure,
                )
                .await?
        }
        Commands::Assets { assets } => {
            assets
                .handle(
                    host_domain,
                    cli.globals.danger_accept_invalid_certs,
                    project,
                    cli.globals.insecure,
                )
                .await?
        }
        Commands::Model { model } => {
            model
                .handle(
                    host_domain,
                    cli.globals.danger_accept_invalid_certs,
                    project,
                    cli.globals.insecure,
                )
                .await?
        }
        Commands::Action { action } => {
            action
                .handle(
                    host_domain,
                    cli.globals.danger_accept_invalid_certs,
                    project,
                    cli.globals.insecure,
                )
                .await?
        }
        Commands::Integration { integration } => {
            integration
                .handle(
                    host_domain,
                    cli.globals.danger_accept_invalid_certs,
                    project,
                    cli.globals.insecure,
                )
                .await?
        }
        Commands::Account { account } => {
            account
                .handle(
                    host_domain,
                    cli.globals.danger_accept_invalid_certs,
                    cli.globals.insecure,
                )
                .await?;
        }
        Commands::App { app } => {
            app.handle(
                host_domain,
                cli.globals.danger_accept_invalid_certs,
                project,
                cli.globals.insecure,
            )
            .await?;
        }
    }

    Ok(())
}
