// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::LogFileMetadata;
use crate::tracing::logger::OrdinaryLogger;
use anyhow::bail;
use async_compression::tokio::bufread::ZstdDecoder;
use bytes::Bytes;
use std::fmt::Formatter;
use std::io::SeekFrom;
use std::{fmt::Display, sync::Arc};
use sysinfo::{Pid, System};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::sync::Mutex;
use tracing::instrument;

#[allow(dead_code)]
struct CpuTimeDisplay(u64);

impl Display for CpuTimeDisplay {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}ms", self.0)
    }
}

#[allow(dead_code)]
struct CpuPercentageDisplay(f32);

impl Display for CpuPercentageDisplay {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:.2}%", self.0)
    }
}

pub enum FileResult {
    /// file, compressed
    File(tokio::fs::File, bool),
    Bytes(Bytes),
}

pub struct OrdinaryMonitorService {
    logger: OrdinaryLogger,

    #[allow(dead_code)]
    pid: Pid,
    #[allow(dead_code)]
    system: Arc<Mutex<System>>,
}

impl OrdinaryMonitorService {
    #[allow(clippy::too_many_arguments)]
    pub fn new(logger: OrdinaryLogger) -> anyhow::Result<Self> {
        let system = System::new_all();

        Ok(OrdinaryMonitorService {
            logger,

            pid: Pid::from(std::process::id() as usize),
            system: Arc::new(Mutex::new(system)),
        })
    }

    #[instrument(skip(self), err)]
    pub async fn add(&self, domain: &str, cnames: &Vec<String>) -> anyhow::Result<()> {
        self.logger.add_domain(domain, cnames)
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

    #[allow(clippy::cast_precision_loss, dead_code)]
    async fn log_sys(system: &Arc<Mutex<System>>, pid: Pid) {
        let mut sys = system.lock().await;

        sys.refresh_all();

        if let Some(process) = sys.process(pid) {
            let cpu_ct = sys.cpus().len();
            let du = process.disk_usage();

            tracing::info!(
                system.cpu.count = cpu_ct,
                system.cpu.usage =  %CpuPercentageDisplay(sys.global_cpu_usage()),

                system.memory.total = %bytesize::ByteSize(sys.total_memory()).display().si_short(),
                system.memory.used = %bytesize::ByteSize(sys.used_memory()).display().si_short(),
                system.memory.free = %bytesize::ByteSize(sys.free_memory()).display().si_short(),
                system.memory.available = %bytesize::ByteSize(sys.available_memory()).display().si_short(),

                process.cpu.usage = %CpuPercentageDisplay(process.cpu_usage() / cpu_ct as f32),
                process.cpu.time = %CpuTimeDisplay(process.accumulated_cpu_time()),

                process.threads = num_threads::num_threads(),

                process.memory.real = %bytesize::ByteSize(process.memory()).display().si_short(),
                process.memory.virtual = %bytesize::ByteSize(process.virtual_memory()).display().si_short(),

                process.disk.read = %bytesize::ByteSize(du.total_read_bytes).display().si_short(),
                process.disk.write = %bytesize::ByteSize(du.total_written_bytes).display().si_short(),
                "info"
            );
        }

        drop(sys);
    }
}
