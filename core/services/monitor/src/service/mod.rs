// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::LogFileMetadata;
use crate::tracing::logger::OrdinaryLogger;
use anyhow::bail;
use async_compression::tokio::bufread::ZstdDecoder;
use bytes::Bytes;
use std::io::SeekFrom;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tracing::instrument;

pub enum FileResult {
    /// file, compressed
    File(tokio::fs::File, bool),
    Bytes(Bytes),
}

pub struct OrdinaryMonitorService {
    logger: OrdinaryLogger,
}

impl OrdinaryMonitorService {
    #[allow(clippy::too_many_arguments)]
    pub fn new(logger: OrdinaryLogger) -> anyhow::Result<Self> {
        Ok(OrdinaryMonitorService { logger })
    }

    #[instrument(skip(self), err)]
    pub fn add(&self, domain: &str, cnames: &Vec<String>) -> anyhow::Result<()> {
        self.logger.add_domain(domain, cnames)
    }

    #[instrument(skip(self), err)]
    pub fn erase(&self, domain: &str, cnames: &Vec<String>) -> anyhow::Result<()> {
        self.logger.erase_domain(domain, cnames)
    }

    #[instrument(skip_all, err)]
    pub async fn metadata(&self, domain: &str) -> anyhow::Result<Vec<LogFileMetadata>> {
        self.logger.list_files(domain).await
    }

    #[allow(clippy::ref_option)]
    #[instrument(name = "files", skip_all, err)]
    pub async fn file(
        &self,
        domain: &str,
        file_name: &str,
        cursor: &Option<usize>,
    ) -> anyhow::Result<FileResult> {
        let (file, compressed) = self.logger.get_file(domain, file_name).await?;

        if let Some(cursor) = cursor {
            let mut res = vec![];

            if compressed {
                let mut buf = ZstdDecoder::new(tokio::io::BufReader::new(file));
                buf.read_to_end(&mut res).await?;
                buf.shutdown().await?;

                if res.len() <= *cursor {
                    bail!(
                        "cursor {cursor} out of range for file with len {}",
                        res.len()
                    )
                }

                res = res[*cursor..].to_vec();
            } else {
                let mut buf = tokio::io::BufReader::new(file);
                buf.seek(SeekFrom::Start(*cursor as u64)).await?;
                buf.read_to_end(&mut res).await?;
            }

            if self.logger.log_size {
                tracing::info!(size = %bytesize::ByteSize(res.len() as u64).display().si_short());
            }

            return Ok(FileResult::Bytes(Bytes::copy_from_slice(&res[..])));
        }

        Ok(FileResult::File(file, compressed))
    }
}
