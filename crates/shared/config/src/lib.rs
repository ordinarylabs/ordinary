#![cfg_attr(docsrs, feature(doc_cfg))]
#![doc = include_str!("../README.md")]
#![doc = include_str!("../docs/app-config-reference.md")]
#![doc = include_str!("../docs/host-config-reference.md")]
#![warn(clippy::all, clippy::pedantic)]
#![expect(clippy::missing_errors_doc)]

// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

#[cfg(feature = "docs")]
pub mod jsonschema;
#[cfg(feature = "docs")]
pub use schemars;

mod app;
pub mod auth;
mod host;
pub mod secrets;
mod tls;
mod wasi;

pub use app::*;
pub use auth::*;
pub use host::*;
pub use tls::*;
pub use wasi::*;

use anyhow::bail;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::env;
use std::fmt::{Display, Write};
use std::path::Path;
use std::process::Command;
use tracing::level_filters::LevelFilter;

pub const COMMIT_HASH: &str = include_str!("../generated/commit");
pub const BUILD_DATE: &str = include_str!("../generated/date");

pub const LETS_ENCRYPT_PRODUCTION_DIRECTORY: &str =
    "https://acme-v02.api.letsencrypt.org/directory";
pub const LETS_ENCRYPT_STAGING_DIRECTORY: &str =
    "https://acme-staging-v02.api.letsencrypt.org/directory";

pub const STANDARD_HTTP_PORT: u16 = 80;
pub const STANDARD_HTTPS_PORT: u16 = 443;
pub const DEFAULT_ALT_HTTP_PORT: u16 = 8080;
pub const DEFAULT_ALT_HTTPS_PORT: u16 = 8443;

pub const NATIVE_REGISTRY: &str = "native";

pub const LOCKFILES_DIRNAME: &str = ".lockfiles";
pub const ORDINARY_DIRNAME: &str = ".ordinary";
pub const APP_CONFIG_JSON_FILENAME: &str = "ordinary.json";
pub const APP_CONFIG_TOML_FILENAME: &str = "ordinary.toml";
pub const APP_BUILD_LOCK_FILENAME: &str = "ordinary.build";
pub const APP_DEPLOY_LOCK_FILENAME: &str = "ordinary.deploy";
pub const HOST_CONFIG_FILENAME: &str = "ordinaryd.json";

// todo: use DnsName to validate: https://docs.rs/rustls-pki-types/latest/src/rustls_pki_types/server_name.rs.html#177
pub static DOMAIN_REGEX: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
    Regex::new(r"^(?:[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?\.)+[a-zA-Z]{2,}$")
        .expect("failed to create regex")
});

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub enum LogLevel {
    Error,
    Warn,
    #[default]
    Info,
    Debug,
    Trace,
}

impl Display for LogLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let str = match self {
            Self::Error => String::from("error"),
            Self::Warn => String::from("warn"),
            Self::Info => String::from("info"),
            Self::Debug => String::from("debug"),
            Self::Trace => String::from("trace"),
        };
        write!(f, "{str}")
    }
}

impl LogLevel {
    #[must_use]
    pub fn to_level_filter(&self) -> LevelFilter {
        match self {
            Self::Error => LevelFilter::ERROR,
            Self::Warn => LevelFilter::WARN,
            Self::Info => LevelFilter::INFO,
            Self::Debug => LevelFilter::DEBUG,
            Self::Trace => LevelFilter::TRACE,
        }
    }
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub enum StdioLogFmt {
    #[default]
    Concise,
    Pretty,
    Json,
}

impl Display for StdioLogFmt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let str = match self {
            Self::Concise => "concise",
            Self::Pretty => "pretty",
            Self::Json => "json",
        };

        write!(f, "{str}")
    }
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct ClientLoggingConfig {
    /// bottom end of the delayed delivery range (seconds)
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    min_delay: Option<u32>,
    /// top end of delayed delivery range (seconds)
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    max_delay: Option<u32>,
    /// max number of events to be buffered on the client
    /// prior to flush.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    max_buffer: Option<u16>,
    /// sets the max number of events in a given request.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    max_batch: Option<u16>,
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub enum RedactedHashAlg {
    None,
    #[default]
    Blake2,
    Blake3,
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub struct ServerLoggingConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    /// base log level for every component
    pub level: Option<LogLevel>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    /// whether storage and certain payload sizes are logged
    pub sizes: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    /// persists JSON formatted log lines to <data-dir>/logs/<domain>/
    pub stored: Option<bool>,

    /// max period of time logs are stored
    ///
    /// default: 72
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub stored_ttl_hrs: Option<u16>,

    /// max size (in bytes) per log file
    ///
    /// default: 10,000,000
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub stored_rotation_size: Option<u64>,

    /// max amount of time a log file is appended to
    /// before being compressed and stored
    ///
    /// default: 60
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub stored_rotation_mins: Option<u16>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    /// logs events to `journald` (only works on Linux distros that use `systemd`)
    pub journald: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    /// logs events to stdio
    pub stdio: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    /// how to format stdio logs
    pub stdio_fmt: Option<StdioLogFmt>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    /// whether span timing is logged
    pub stdio_timing: Option<bool>,

    /// whether to log incoming request IP addresses
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub ips: Option<bool>,
    /// whether to log HTTP response/request headers
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub headers: Option<bool>,
    /// whether and how HTTP credential headers should be
    /// hashed or redacted.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub credentials: Option<RedactedHashAlg>,
    /// whether span timing should be logged.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub timing: Option<bool>,
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub struct LoggingConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub client: Option<ClientLoggingConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub server: Option<ServerLoggingConfig>,
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub struct MetricsConfig {
    /// port that the `/metrics` endpoint will live
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub port: Option<u16>,
}

/// Compression algorithms
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, PartialEq)]
pub enum CompressionAlgorithm {
    Uncompressed,
    Gzip,
    Zstd { level: u8 },
    Brotli,
    Deflate,
    All,
}

impl CompressionAlgorithm {
    #[must_use]
    pub fn as_u8(&self) -> u8 {
        match self {
            Self::Uncompressed => 0,
            Self::Gzip => 1,
            Self::Zstd { level: _ } => 2,
            Self::Brotli => 3,
            Self::Deflate => 4,
            Self::All => 255,
        }
    }

    #[must_use]
    pub fn from_u8(val: u8, lvl: Option<u8>) -> Self {
        match val {
            0 => Self::Uncompressed,
            1 => Self::Gzip,
            2 => Self::Zstd {
                level: lvl.unwrap_or(17),
            },
            3 => Self::Brotli,
            4 => Self::Deflate,
            _ => Self::All,
        }
    }

    #[must_use]
    pub fn as_char(&self) -> char {
        match self {
            Self::Uncompressed => '0',
            Self::Gzip => '1',
            Self::Zstd { level: _ } => '2',
            Self::Brotli => '3',
            Self::Deflate => '4',
            Self::All => 'A',
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Uncompressed => "uncompressed",
            Self::Gzip => "gzip",
            Self::Zstd { level: _ } => "zstd",
            Self::Brotli => "br",
            Self::Deflate => "deflate",
            Self::All => "all",
        }
    }
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub struct ErrorConfig {
    /// Refers to the asset by path.
    ///
    /// Returns as the fallback when a route is missing.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub asset: Option<String>,
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct LifecycleBeforeAfterScripts {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub before: Option<Vec<Vec<String>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub after: Option<Vec<Vec<String>>>,
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct TopLevelLifecycle {
    /// run before every lifecycle operation
    pub before_all: Option<Vec<Vec<String>>>,

    /// configure build lifecycle hooks
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub build: Option<LifecycleBeforeAfterScripts>,
}

pub fn exec_script(
    proj_path: &Path,
    argument: &Option<String>,
    scripts: &Vec<Vec<String>>,
) -> anyhow::Result<()> {
    let curr_dir = env::current_dir()?;
    env::set_current_dir(proj_path)?;

    for script in scripts {
        let mut script_iter = script.iter();

        if let Some(command) = script_iter.next() {
            let mut command_str = command.clone();
            let mut command = Command::new(command);

            for arg in script_iter {
                write!(command_str, " {arg}")?;
                command.arg(arg);
            }

            tracing::info!(cmd = %command_str, "exec");

            let output = match &argument {
                Some(arg) => command.arg(arg).output()?,
                None => command.output()?,
            };

            if !output.status.success() {
                let stderr = str::from_utf8(&output.stderr)?;
                let stdout = str::from_utf8(&output.stdout)?;

                tracing::error!(%stderr, %stdout, "failed");
                bail!(stderr.to_string());
            }
        }
    }

    env::set_current_dir(curr_dir)?;

    Ok(())
}
