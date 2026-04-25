// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::cmds::accounts::get_current_account;
use clap::Subcommand;
use clio::ClioPath;
use comfy_table::Table;
use ordinary_api::client::OrdinaryApiClient;
use ordinary_monitor::LogFileMetadata;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub enum LogFormat {
    /// all logs that match query
    All,
    /// top logs that match query
    Top,
    /// count of logs that match query
    Count,
}

impl LogFormat {
    fn as_str(&self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Top => "top",
            Self::Count => "count",
        }
    }
}

impl clap::ValueEnum for LogFormat {
    fn value_variants<'a>() -> &'a [Self] {
        &[Self::All, Self::Top, Self::Count]
    }

    fn to_possible_value(&self) -> Option<clap::builder::PossibleValue> {
        match self {
            Self::All => Some(clap::builder::PossibleValue::new("all")),
            Self::Top => Some(clap::builder::PossibleValue::new("top")),
            Self::Count => Some(clap::builder::PossibleValue::new("count")),
        }
    }
}

#[derive(Subcommand, Debug)]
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
    /// restart a running instance of the application
    Restart,
    // /// fully erase all content of the application from the host
    // Erase,
    /// download an application as static files
    Download {
        /// url override. will use project domain by default
        #[arg(short, long)]
        url: Option<String>,
        /// where to store downloaded files
        #[arg(short, long, value_parser = clap::value_parser!(ClioPath).exists().is_dir(), default_value = "out")]
        out: ClioPath,
    },
    /// query application logs
    Logs {
        #[command(subcommand)]
        logs: Logs,
    },
    /// manage application accounts
    Accounts {
        #[command(subcommand)]
        accounts: Accounts,
    },
}

#[derive(Subcommand, Debug)]
pub enum Logs {
    /// sync files, indexes and tables
    Sync {
        #[command(subcommand)]
        sync: Sync,
    },
    /// search the tantivy index
    Search {
        /// format
        format: LogFormat,

        /// [reference](https://quickwit.io/docs/reference/query-language)
        query: String,

        #[arg(long)]
        /// limit (when using 'top' format)
        limit: Option<usize>,

        #[arg(short, long)]
        /// whether to sync from remote
        sync: Option<bool>,
    },
}

#[derive(Subcommand, Debug)]
pub enum Sync {
    /// get information about remote and local log files.
    ///
    /// - "✅" remote and local are synced
    /// - "❌" not found on remote *or* local
    /// - "⚠️" present on both but local is out of sync
    Info,

    /// sync a single file.
    File {
        /// file name
        name: String,
    },

    /// repair local state for all out of sync (⚠️) and remote
    /// files not yet downloaded (❌).
    All {
        #[arg(short, long)]
        /// download all files from the server,
        /// overwriting everything you have locally.
        ///
        /// Note: will preserve the state of any files the server
        /// no longer has a record of.
        force: Option<bool>,
    },
}

#[derive(Subcommand, Debug)]
pub enum Accounts {
    /// list application accounts
    List,
}

impl App {
    #[allow(clippy::missing_panics_doc)]
    pub async fn handle(
        &self,
        api_domain: Option<&str>,
        accept_invalid_certs: bool,
        project: &str,
        insecure: bool,
    ) -> anyhow::Result<()> {
        let account = get_current_account(insecure)?;
        let client = OrdinaryApiClient::new(
            &account.host,
            &account.name,
            api_domain,
            accept_invalid_certs,
            crate::USER_AGENT,
            false,
        )?;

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
            Self::Restart => {
                let port = client.restart(project).await?;
                tracing::info!("running on port: {port}");
            }
            // Self::Erase => {
            //     tracing::info!("todo: erase {project}");
            // }
            Self::Download { url, out } => {
                let out = out.to_str().expect("failed to convert to string");

                if let Some(url) = url {
                    ordinary_download::download(project, url, out).await?;
                } else {
                    ordinary_download::download(
                        project,
                        &format!("https://{}", account.project),
                        out,
                    )
                    .await?;
                }
            }
            Self::Logs { logs } => match logs {
                Logs::Search {
                    format,
                    query,
                    limit,
                    sync,
                } => {
                    if sync == &Some(true) {
                        client.app_logs_sync(project, None, None).await?;
                    }

                    let res = client.app_logs_search(project, query, format.as_str(), limit)?;

                    print!("{res}");
                }
                Logs::Sync { sync } => match sync {
                    Sync::Info => {
                        let remote_metadata = client.app_logs_remote_metadata(project).await?;
                        let local_metadata = client.app_logs_local_metadata(project)?;

                        Self::print_logs_metadata_table(remote_metadata, local_metadata)?;
                    }
                    Sync::All { force } => {
                        client.app_logs_sync(project, *force, None).await?;
                    }
                    Sync::File { name } => {
                        client.app_logs_sync(project, None, Some(name)).await?;
                    }
                },
            },
            Self::Accounts { accounts } => match accounts {
                Accounts::List => {
                    let res = client.app_accounts_list(project).await?;

                    print!("{res}");
                }
            },
        }

        Ok(())
    }

    fn print_logs_metadata_table(
        remote_metadata_vec: Vec<LogFileMetadata>,
        local_metadata_vec: Vec<LogFileMetadata>,
    ) -> anyhow::Result<()> {
        let mut table = Table::new();
        table.set_header(vec!["file", "lines", "size", "remote", "local"]);

        let mut rows_map = BTreeMap::new();

        for metadata in remote_metadata_vec {
            rows_map.insert(
                metadata.name.clone(),
                vec![
                    metadata.name.clone(),
                    metadata.lines.to_string(),
                    metadata.size.to_string(),
                    "✅".to_string(),
                    "❌".to_string(),
                ],
            );
        }

        for metadata in local_metadata_vec {
            if let Some(row) = rows_map.get_mut(&metadata.name) {
                if row[1] != metadata.lines.to_string() || row[2] != metadata.size.to_string() {
                    row[4] = "⚠️".to_string();
                } else {
                    row[4] = "✅".to_string();
                }

                let local_size = bytesize::ByteSize(metadata.size).display().si_short();
                let remote_size = bytesize::ByteSize(row[2].parse()?).display().si_short();

                row[1] = format!("{}/{}", metadata.lines, row[1]);
                row[2] = format!("{local_size}/{remote_size}");
            } else {
                rows_map.insert(
                    metadata.name.clone(),
                    vec![
                        metadata.name.clone(),
                        metadata.lines.to_string(),
                        format!("{}", bytesize::ByteSize(metadata.size).display().si_short()),
                        "❌".to_string(),
                        "✅".to_string(),
                    ],
                );
            }
        }

        for (_, row) in rows_map {
            table.add_row(row);
        }

        println!("\n{table}\n");

        Ok(())
    }
}
