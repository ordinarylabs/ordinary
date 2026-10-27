// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::LogFileMetadata;
use crate::tracing::layer::{OrdinaryLayer, OrdinaryWorkerGuard};
use anyhow::bail;
use fs_err::create_dir_all;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use time::UtcDateTime;
use time::format_description::BorrowedFormatItem;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::format::FmtSpan;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

#[derive(Clone)]
pub struct OrdinaryLogger {
    logs_dir: PathBuf,
    pub log_sizes: bool,
    guard: Arc<Option<OrdinaryWorkerGuard>>,
    date_format: &'static [BorrowedFormatItem<'static>],
}

impl OrdinaryLogger {
    /// initializes the registry
    #[expect(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
    pub fn new(
        stored: bool,
        stdio: bool,
        stdio_fmt: &str,
        journald: bool,
        logs_dir: &Path,
        filter: EnvFilter,
        ttl_hours: u16,
        rotation_mins: u16,
        rotation_file_size: usize,
        date_format: &'static [BorrowedFormatItem<'static>],
        log_sizes: bool,
        stdio_logs_timing: bool,
    ) -> anyhow::Result<OrdinaryLogger> {
        create_dir_all(logs_dir)?;

        let concise_layer = if stdio && stdio_fmt == "concise" {
            Some(
                tracing_subscriber::fmt::layer()
                    .with_target(false)
                    .with_span_events(if stdio_logs_timing {
                        FmtSpan::CLOSE
                    } else {
                        FmtSpan::NONE
                    }),
            )
        } else {
            None
        };

        let pretty_layer =
            if stdio && stdio_fmt == "pretty" {
                Some(tracing_subscriber::fmt::layer().pretty().with_span_events(
                    if stdio_logs_timing {
                        FmtSpan::CLOSE
                    } else {
                        FmtSpan::NONE
                    },
                ))
            } else {
                None
            };

        let journald_layer = if journald {
            Some(tracing_journald::layer()?)
        } else {
            None
        };

        let stdio_json = stdio && stdio_fmt == "json";

        let (ordinary_layer, guard) = if stored || stdio_json {
            let (ordinary_layer, guard) = OrdinaryLayer::new(
                stdio_json,
                stored,
                logs_dir,
                ttl_hours,
                rotation_mins,
                rotation_file_size,
                date_format,
            )?;

            (Some(ordinary_layer), Some(guard))
        } else {
            (None, None)
        };

        tracing_subscriber::registry()
            .with(filter)
            .with(concise_layer)
            .with(pretty_layer)
            .with(journald_layer)
            .with(ordinary_layer)
            .init();

        let logger = Self {
            logs_dir: logs_dir.to_path_buf(),
            guard: Arc::new(guard),
            log_sizes,
            date_format,
        };

        Ok(logger)
    }

    pub fn add_domain(&self, domain: &str, cnames: &[String]) -> anyhow::Result<()> {
        if let Some(guard) = &*self.guard {
            guard.add_route(domain.to_owned(), cnames.to_vec())?;
        }
        Ok(())
    }

    pub fn erase_domain(&self, domain: &str, cnames: &[String]) -> anyhow::Result<()> {
        if let Some(guard) = &*self.guard {
            guard.remove_route(domain.to_owned(), cnames.to_vec())?;
        }
        Ok(())
    }

    pub async fn list_files(&self, domain: &str) -> anyhow::Result<Vec<LogFileMetadata>> {
        let mut dir_res = tokio::fs::read_dir(self.logs_dir.join(domain)).await?;
        let mut log_files = vec![];

        while let Some(entry) = dir_res.next_entry().await? {
            if let Some(name) = entry.file_name().to_str() {
                let name = if let Some(name) = name.strip_suffix(".zst") {
                    name
                } else {
                    name
                };

                log_files.push(LogFileMetadata {
                    name: name.to_string(),
                    size: entry.metadata().await?.len(),
                });
            }
        }

        log_files.sort_by(|a, b| a.name.cmp(&b.name));

        Ok(log_files)
    }

    pub async fn get_file(
        &self,
        domain: &str,
        file_name: &str,
    ) -> anyhow::Result<(tokio::fs::File, bool)> {
        // sanitizes
        if let Some(file_name) = Path::new(file_name).file_name()
            && let Some(file_name_str) = file_name.to_str()
        {
            UtcDateTime::parse(file_name_str, self.date_format)?;

            let mut file_path = self.logs_dir.join(domain).join(file_name_str);

            if file_path.exists() {
                let file = tokio::fs::File::open(&file_path).await?;
                return Ok((file, false));
            }

            file_path.add_extension("zst");

            if !file_path.exists() {
                bail!("file does not exist");
            }

            let file = tokio::fs::File::open(&file_path).await?;
            Ok((file, true))
        } else {
            bail!("invalid file name");
        }
    }
}
