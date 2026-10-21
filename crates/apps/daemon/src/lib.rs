#![doc = include_str!("../README.md")]
#![doc = include_str!("../docs/cli-reference.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::missing_errors_doc)]

// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

pub mod cmds;

use clap::{Args, Parser, Subcommand};
use clio::ClioPath;
use ordinary_config::{OrdinaryAppConfig, OrdinaryHostConfig, ServerLoggingConfig};
use ordinary_monitor::LOG_FILE_FORMAT;
use ordinary_monitor::tracing::logger::OrdinaryLogger;
use ordinary_server_utils::ProvisionMode;
use std::fmt::Display;
use std::fs::DirEntry;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct ProvisionModeWrapper(ProvisionMode);

impl clap::ValueEnum for ProvisionModeWrapper {
    fn value_variants<'a>() -> &'a [ProvisionModeWrapper] {
        &[
            ProvisionModeWrapper(ProvisionMode::SelfSigned),
            ProvisionModeWrapper(ProvisionMode::LetsEncryptStaging),
            ProvisionModeWrapper(ProvisionMode::LetsEncryptProduction),
            ProvisionModeWrapper(ProvisionMode::Custom),
        ]
    }

    fn to_possible_value(&self) -> Option<clap::builder::PossibleValue> {
        match self.0 {
            ProvisionMode::SelfSigned => Some(clap::builder::PossibleValue::new("self-signed")),
            ProvisionMode::LetsEncryptStaging => Some(clap::builder::PossibleValue::new("staging")),
            ProvisionMode::LetsEncryptProduction => {
                Some(clap::builder::PossibleValue::new("production"))
            }
            ProvisionMode::Custom => Some(clap::builder::PossibleValue::new("custom")),
        }
    }
}

impl Display for ProvisionModeWrapper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Parser, Debug)]
#[command(version = concat!(env!("CARGO_PKG_VERSION"), " (", env!("COMMIT_HASH"), ")"), about, long_about = None)]
#[command(propagate_version = true)]
pub struct Cli {
    #[command(subcommand)]
    pub commands: Commands,

    #[command(flatten)]
    pub global_args: GlobalArgs,
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Args, Clone)]
pub struct GlobalArgs {
    /// specify the data directory
    #[arg(long, global = true, default_value_t = std::env::home_dir().expect("failed to get home dir").join(".ordinary").to_str().expect("failed to convert to str").to_string())]
    pub data_dir: String,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// initialize the environment for an Ordinary host server
    Init {
        /// domain name for host endpoint
        domain: String,

        /// instance user password
        #[arg(long, default_value_t = String::from("password"))]
        password: String,

        /// store the MFA key locally instead of displaying a QR code
        #[arg(long, default_value_t = false)]
        mfa_stored: bool,

        /// contacts for the host domain cert provisioning
        #[arg(long, value_delimiter = ',', num_args = 1..)]
        contacts: Vec<String>,

        /// domains that apps can subdomain off of.
        ///
        /// i.e. when `example.com` is passed, `my.example.com` is
        /// considered a valid app domain.
        #[arg(long, value_delimiter = ',', num_args = 1..)]
        base_app_domains: Vec<String>,

        /// list of applications that have access to API server
        /// level commands (i.e. API server invite token generation)
        ///
        /// currently intended to enable API server admins to set up a
        /// web-based registration portal.
        #[arg(long, value_delimiter = ',', num_args = 0..)]
        privileged_domains: Option<Vec<String>>,
    },
    /// start the Ordinary Host server
    Host {
        #[command(flatten)]
        app_host: AppHost,

        /// give each app its own port
        #[arg(long, default_value_t = false)]
        dedicated_ports: bool,

        /// whether to expose the [OpenAPI](https://swagger.io/specification/) JSON at `/openapi`
        ///
        /// Note: this will automatically be turned on when `--swagger` is passed.
        #[arg(long, default_value_t = false)]
        openapi: bool,

        /// whether to expose the [Swagger](https://swagger.io) docs at `/swagger`
        #[arg(long, default_value_t = false)]
        swagger: bool,
    },
    /// start an Ordinary Application server
    App {
        #[command(flatten)]
        app_host: AppHost,

        /// specify which host (defaults to the first in listed in `ordinary.json`)
        #[arg(long)]
        host: Option<String>,
    },
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Args)]
pub struct AppHost {
    /// path to app/host project directory.
    #[arg(short, long, value_parser = clap::value_parser!(ClioPath).exists().is_dir(), default_value = ".")]
    pub project: ClioPath,

    /// what mode TLS certs should be provisioned in
    #[arg(long, default_value_t = ProvisionModeWrapper(ProvisionMode::SelfSigned))]
    pub provision: ProvisionModeWrapper,

    /// specify HTTPS port for server
    #[arg(long)]
    pub https_port: Option<u16>,

    /// specify HTTP port for server
    #[arg(long)]
    pub http_port: Option<u16>,

    /// run without HTTPS
    #[arg(long, default_value_t = false)]
    pub insecure: bool,

    /// run with insecure cookies
    #[arg(long, default_value_t = false)]
    pub insecure_cookies: bool,

    /// set to `true` to bypass verification of proxy domain and CNAME
    /// DNS TXT records.
    ///
    /// **IMPORTANT**: should ONLY be used for local development
    /// and testing.
    #[arg(long, default_value_t = false)]
    pub danger_dns_no_verify: bool,
}

fn traverse(dir: &Path, cb: &dyn Fn(&DirEntry)) -> std::io::Result<()> {
    if dir.is_dir() {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                traverse(&path, cb)?;
            } else {
                cb(&entry);
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_lines)]
pub fn setup(
    cli: &Cli,
    level: Option<&String>,
) -> anyhow::Result<(Option<OrdinaryLogger>, ServerLoggingConfig)> {
    let (logs_dir, logging) = match &cli.commands {
        Commands::App { app_host, .. } => {
            let config = OrdinaryAppConfig::get(app_host.project.to_path_buf(), None, true)?;

            (
                Path::new(&cli.global_args.data_dir)
                    .join("apps")
                    .join(config.domain(None)?)
                    .join("logs"),
                config
                    .logging
                    .unwrap_or_default()
                    .server
                    .unwrap_or_default(),
            )
        }
        Commands::Init { domain, .. } => (
            Path::new(&cli.global_args.data_dir)
                .join("hosts")
                .join(domain)
                .join("logs"),
            OrdinaryHostConfig::default()
                .logging
                .unwrap_or_default()
                .server
                .unwrap_or_default(),
        ),
        Commands::Host { app_host, .. } => {
            let config = OrdinaryHostConfig::get(app_host.project.to_path_buf(), true)?;
            config.validate()?;

            (
                Path::new(&cli.global_args.data_dir)
                    .join("hosts")
                    .join(&config.domain)
                    .join("logs"),
                config
                    .logging
                    .unwrap_or_default()
                    .server
                    .unwrap_or_default(),
            )
        }
    };

    let logging_clone = logging.clone();

    std::fs::create_dir_all(&logs_dir)?;

    let log_level = logging.level.unwrap_or_default();

    let log_level_str = if let Some(level) = level {
        level.clone()
    } else {
        log_level.to_string()
    };

    let directives = [
        ("ordinary_config", &log_level_str),       // config
        ("ordinary_doctor", &log_level_str),       // doctor
        ("ordinary_build", &log_level_str),        // build
        ("ordinary_build_utils", &log_level_str),  // build_utils
        ("ordinary_test_utils", &log_level_str),   // test_utils
        ("ordinary_builtins", &log_level_str),     // builtins
        ("ordinary_assets", &log_level_str),       // assets
        ("ordinary_modify", &log_level_str),       // modify
        ("ordinary_types", &log_level_str),        // types
        ("ordinary_server_utils", &log_level_str), // utils
        ("ordinary_auth", &log_level_str),         // auth
        ("ordinary_host", &log_level_str),         // api
        ("ordinary_app", &log_level_str),          // app
        ("ordinary_function", &log_level_str),     // functions
        ("ordinary_extension", &log_level_str),    // extension
        ("ordinary_storage", &log_level_str),      // storage
        ("ordinary_monitor", &log_level_str),      // storage
        ("tower_http", &log_level_str),            // http
        ("axum::rejection", &"trace".into()),      // http
        ("axum::serve", &log_level_str),           // http
    ];

    let mut directives_string = format!("ordinaryd={log_level_str}");

    for (lib, lvl) in directives {
        directives_string = format!("{directives_string},{lib}={lvl}");
    }

    let filter = tracing_subscriber::EnvFilter::builder()
        .with_default_directive(log_level.to_level_filter().into())
        .parse(directives_string)?;

    let logger = if logging.stored == Some(true) || logging.stdio == Some(true) || level.is_some() {
        let mut args = None;

        if let Commands::Host { app_host, .. } = &cli.commands {
            args = Some(app_host);
        }

        if let Commands::App { app_host, .. } = &cli.commands {
            args = Some(app_host);
        }

        if let Some(AppHost { .. }) = args {
            Some(OrdinaryLogger::new(
                logging.stored == Some(true),
                logging.stdio == Some(true) || level.is_some(),
                &logging.stdio_fmt.unwrap_or_default().to_string(),
                logging.journald == Some(true),
                &logs_dir,
                filter,
                logging.stored_ttl_hrs.unwrap_or(72),
                logging.stored_rotation_mins.unwrap_or(60),
                usize::try_from(logging.stored_rotation_size.unwrap_or(10_000_000))?,
                LOG_FILE_FORMAT,
                logging.sizes == Some(true),
                logging.stdio_timing == Some(true),
            )?)
        } else {
            None
        }
    } else {
        None
    };

    std::panic::set_hook(Box::new(|info| {
        if let Some(msg) = info.payload_as_str()
            && let Some(loc) = info.location()
        {
            tracing::error!(%loc, msg, "panic");
        } else if let Some(loc) = info.location() {
            tracing::error!(%loc, "panic");
        }
    }));

    Ok((logger, logging_clone))
}

#[allow(clippy::too_many_lines, clippy::missing_panics_doc)]
pub async fn run(
    cli: &Cli,
    logger: Option<OrdinaryLogger>,
    logging: ServerLoggingConfig,
) -> anyhow::Result<()> {
    match &cli.commands {
        Commands::App { app_host, host } => {
            Box::pin(cmds::app::run(
                &app_host.project.to_path_buf(),
                host.as_deref(),
                &cli.global_args.data_dir,
                logging.sizes == Some(true),
                app_host.insecure,
                app_host.insecure_cookies,
                logging.headers == Some(true),
                logging.ips == Some(true),
                app_host.https_port,
                app_host.http_port,
                &app_host.provision.0,
                app_host.danger_dns_no_verify,
            ))
            .await?;
        }
        Commands::Init {
            domain,
            password,
            mfa_stored,
            contacts,
            base_app_domains,
            privileged_domains,
        } => {
            cmds::init::run(
                domain,
                password,
                &cli.global_args.data_dir,
                100_000_000,
                *mfa_stored,
                contacts,
                base_app_domains,
                privileged_domains,
                logger,
            )
            .await?;
        }
        Commands::Host {
            app_host,
            dedicated_ports,
            openapi,
            swagger,
            ..
        } => {
            cmds::host::run(
                &app_host.project.to_path_buf(),
                &cli.global_args.data_dir,
                100_000_000,
                logging.sizes == Some(true),
                app_host.insecure,
                app_host.insecure_cookies,
                logging.headers == Some(true),
                logging.ips == Some(true),
                app_host.https_port,
                app_host.http_port,
                &app_host.provision.0,
                logging.stored == Some(true),
                logger,
                logging.credentials,
                *dedicated_ports,
                *openapi,
                *swagger,
                app_host.danger_dns_no_verify,
            )
            .await?;
        }
    }

    Ok(())
}
