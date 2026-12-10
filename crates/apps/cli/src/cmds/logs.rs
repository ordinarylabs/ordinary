// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use clap::Subcommand;
use comfy_table::Table;
use ordinary_monitor::LogFileMetadata;
use std::collections::BTreeMap;

#[derive(Subcommand, Debug)]
pub enum Logs {
    /// sync files, indexes and tables
    Sync {
        #[command(subcommand)]
        sync: Sync,
    },
    /// list all log files
    #[clap(visible_aliases(["ls"]))]
    List,
    /// read one or all files to stdout
    Read {
        #[arg(short, long)]
        /// name of the log file to read
        name: Option<String>,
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

pub fn print_logs_metadata_table(
    remote_metadata_vec: Vec<LogFileMetadata>,
    local_metadata_vec: Vec<LogFileMetadata>,
) {
    let mut table = Table::new();
    table.set_header(vec!["file", "size", "remote", "local"]);

    let mut rows_map = BTreeMap::new();

    for metadata in remote_metadata_vec {
        rows_map.insert(
            metadata.name.clone(),
            vec![
                metadata.name.clone(),
                format!("{}", bytesize::ByteSize(metadata.size).display().si_short()),
                "✅".to_string(),
                "❌".to_string(),
            ],
        );
    }

    for metadata in local_metadata_vec {
        if let Some(row) = rows_map.get_mut(&metadata.name) {
            let local_size = format!("{}", bytesize::ByteSize(metadata.size).display().si_short());

            if row[1] == local_size {
                row[3] = "✅".to_string();
            } else {
                row[3] = "⚠️".to_string();
            }

            row[1] = format!("{local_size}/{}", row[1]);
        } else {
            rows_map.insert(
                metadata.name.clone(),
                vec![
                    metadata.name.clone(),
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
}
