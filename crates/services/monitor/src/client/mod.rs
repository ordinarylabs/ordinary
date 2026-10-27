// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

mod sqlite;

use crate::LogFileMetadata;
use fs_err::{File, read_to_string};
use rusqlite::Connection;
use serde::Deserialize;
use std::env::home_dir;
use std::fmt::{Debug, Display, Formatter};
use std::io;
use std::io::Write as W;
use std::path::PathBuf;
use tracing::instrument;

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub enum QueryFormat {
    All,
    Count,
    Top,
}

impl QueryFormat {
    fn format(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match *self {
            Self::All => write!(f, "all"),
            Self::Count => write!(f, "count"),
            Self::Top => write!(f, "top"),
        }
    }
}

impl Display for QueryFormat {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        self.format(f)
    }
}

impl Debug for QueryFormat {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        self.format(f)
    }
}

pub struct OrdinaryMonitorClient {
    logs_dir: PathBuf,
}

impl OrdinaryMonitorClient {
    #[expect(clippy::missing_panics_doc)]
    pub fn new(domain: &str) -> anyhow::Result<Self> {
        let logs_dir = home_dir()
            .expect("home dir doesn't exist")
            .join(".ordinary")
            .join("logs")
            .join(domain);

        let file_dir = logs_dir.join("files");
        std::fs::create_dir_all(&file_dir)?;

        Ok(Self { logs_dir })
    }

    #[instrument(skip_all, err)]
    pub fn store(&self, name: &str, file_bytes: &[u8], force: bool) -> anyhow::Result<()> {
        let file_path = self.logs_dir.join("files").join(name);

        let mut file = if force {
            File::create(&file_path)?
        } else {
            fs_err::OpenOptions::new()
                .append(true)
                .create(true)
                .open(&file_path)?
        };

        file.write_all(file_bytes.as_ref())?;
        file.flush()?;
        tracing::info!(path = %file_path.display(), "stored");

        Ok(())
    }

    pub fn metadata(&self) -> anyhow::Result<Vec<LogFileMetadata>> {
        let dir_path = self.logs_dir.join("files");
        let mut out = vec![];

        for entry in fs_err::read_dir(dir_path)? {
            let entry = entry?;

            if let Ok(file_name) = entry.file_name().into_string() {
                let mut file = File::open(entry.path())?;

                let mut target = vec![];
                let mut encoder = zstd::Encoder::new(&mut target, 17)?;

                io::copy(&mut file, &mut encoder)?;
                encoder.finish()?;

                out.push(LogFileMetadata {
                    name: file_name,
                    size: target.len() as u64,
                });
            }
        }

        Ok(out)
    }

    pub fn file_list(&self) -> anyhow::Result<()> {
        let dir_path = self.logs_dir.join("files");

        let mut files = vec![];

        for entry in fs_err::read_dir(dir_path)? {
            let entry = entry?;

            if let Some(name) = entry.path().file_name() {
                files.push(format!("{}", name.display()));
            }
        }

        files.sort();

        for file in files {
            println!("{file}");
        }

        Ok(())
    }

    pub fn file_read(&self, name: &str) -> anyhow::Result<()> {
        let file_path = self.logs_dir.join("files").join(name);

        let file_string = read_to_string(file_path)?;
        println!("{file_string}");

        Ok(())
    }

    pub fn file_read_all(&self) -> anyhow::Result<()> {
        let dir_path = self.logs_dir.join("files");

        let mut file_paths = vec![];

        for entry in fs_err::read_dir(dir_path)? {
            let entry = entry?;

            file_paths.push(entry.path());
        }

        file_paths.sort();

        for file_path in file_paths {
            let file_string = read_to_string(file_path)?;
            println!("{file_string}");
        }

        Ok(())
    }

    /// returns a cursor when should refetch
    pub fn should_refetch(&self, remote_file: &LogFileMetadata) -> anyhow::Result<Option<u64>> {
        let dir_path = self.logs_dir.join("files");

        for entry in fs_err::read_dir(dir_path)? {
            let entry = entry?;

            if let Ok(file_name) = entry.file_name().into_string()
                && file_name == remote_file.name
            {
                let mut file = File::open(entry.path())?;

                let mut target = vec![];
                let mut encoder = zstd::Encoder::new(&mut target, 17)?;

                io::copy(&mut file, &mut encoder)?;
                encoder.finish()?;

                if (target.len() as u64) == remote_file.size {
                    return Ok(None);
                }

                return Ok(Some(file.metadata()?.len()));
            }
        }

        Ok(Some(0))
    }

    #[must_use]
    pub fn sqlite_path(&self) -> PathBuf {
        sqlite::path(&self.logs_dir)
    }

    #[instrument(name = "query:connect", skip_all, err)]
    pub fn sqlite_connect(&self) -> anyhow::Result<Connection> {
        sqlite::connect(&self.logs_dir)
    }

    #[instrument(name = "query:index", skip_all, err)]
    pub fn sqlite_index(
        &self,
        conn: &Connection,
        name: &str,
        cursor: Option<u64>,
        force: bool,
    ) -> anyhow::Result<()> {
        sqlite::index(self, conn, name, cursor, force)
    }

    #[instrument(name = "query", skip_all, err)]
    pub fn sqlite_query(
        &self,
        query: &str,
        json_columns: Option<&Vec<String>>,
    ) -> anyhow::Result<String> {
        sqlite::query(self, query, json_columns)
    }
}
