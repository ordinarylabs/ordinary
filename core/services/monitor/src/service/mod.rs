// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::LogFileMetadata;
use std::fmt::Write;

use crate::LOG_FILE_FORMAT;
use anyhow::bail;
use async_compression::Level;
use async_compression::tokio::bufread::ZstdDecoder;
use async_compression::tokio::write::ZstdEncoder;
use bytes::Bytes;
use hashbrown::HashMap;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Formatter;
use std::io::{BufRead, Write as W};
use std::path::Path;
use std::{fmt::Display, path::PathBuf, sync::Arc, time::Duration};
use sysinfo::{MINIMUM_CPU_UPDATE_INTERVAL, Pid, System};
use time::UtcDateTime;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
use tokio::sync::{Mutex, RwLock};
use tracing::{Instrument, Span, info_span, instrument};

mod sync;

struct CpuTimeDisplay(u64);

impl Display for CpuTimeDisplay {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}ms", self.0)
    }
}

struct CpuPercentageDisplay(f32);

impl Display for CpuPercentageDisplay {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:.2}%", self.0)
    }
}

pub enum FileResult {
    File(tokio::fs::File),
    Bytes(Bytes),
}

/// `<file_name, metadata>`
type DomainMetadata = BTreeMap<String, LogFileMetadata>;

type DomainsMap = HashMap<String, (PathBuf, usize, UtcDateTime, DomainMetadata)>;

pub struct OrdinaryMonitorService {
    span: Span,
    dir: PathBuf,

    domains: Arc<RwLock<DomainsMap>>,

    sync_interval: (u64, u64),
    max_ttl_days: u16,
    max_log_line_count: usize,
    max_log_file_size: u64,
    max_log_file_duration_min: u16,

    cursors: Arc<Mutex<(Option<PathBuf>, usize)>>,

    api_domain: String,
    log_size: bool,

    pid: Pid,
    system: Arc<Mutex<System>>,
}

async fn sync_metadata(metadata_path: &Path, metadata: &mut DomainMetadata) -> anyhow::Result<()> {
    let metadata_file = tokio::fs::File::create(metadata_path).await?;
    let mut metadata_file = metadata_file.into_std().await;
    serde_json::to_writer(&mut metadata_file, &metadata)?;
    metadata_file.flush()?;

    Ok(())
}

pub(crate) async fn new_archive_file(
    archive_path: &Path,
    metadata_path: &Path,
    mut metadata: DomainMetadata,
) -> anyhow::Result<(PathBuf, usize, UtcDateTime, DomainMetadata)> {
    let start = UtcDateTime::now();
    let file_name = start.format(&LOG_FILE_FORMAT)?;

    let file = fs_err::File::create(archive_path.join(&file_name))?;

    metadata.insert(
        file_name.clone(),
        LogFileMetadata {
            name: file_name,
            lines: 0,
            size: 0,
            start: start.unix_timestamp(),
            end: None,
        },
    );

    sync_metadata(metadata_path, &mut metadata).await?;
    Ok((file.path().to_path_buf(), 0, start, metadata))
}

async fn compress_archive_file(
    log_size: bool,
    path: &Path,
    count: usize,
    metadata: &mut DomainMetadata,
    file_name: &str,
    src_size: u64,
    archive_path: &Path,
) -> anyhow::Result<()> {
    let mut dest_file =
        tokio::fs::File::create(archive_path.join(format!("{file_name}.zst"))).await?;
    let mut encoder = ZstdEncoder::with_quality(&mut dest_file, Level::Precise(17));

    let mut src = vec![];

    let mut src_file = tokio::fs::File::open(&path).await?;
    src_file.read_to_end(&mut src).await?;

    encoder.write_all(&src).await?;
    encoder.flush().await?;
    encoder.shutdown().await?;

    dest_file.flush().await?;
    let compressed = dest_file.metadata().await?.len();

    if let Some(file_metadata) = metadata.get_mut(file_name) {
        file_metadata.lines = count;
        file_metadata.size = src_size;
        file_metadata.end = Some(UtcDateTime::now().unix_timestamp());
    }

    if log_size {
        tracing::info!(size.compressed = %bytesize::ByteSize(compressed).display().si_short(), "archived");
    } else {
        tracing::info!("archived");
    }

    Ok(())
}

impl OrdinaryMonitorService {
    async fn setup_for_domain(
        dir: &Path,
        domains_map: &mut DomainsMap,
        domain: &str,
        log_size: bool,
    ) -> anyhow::Result<()> {
        let archive_path = dir.join("archive").join(domain);
        tokio::fs::create_dir_all(&archive_path).await?;

        let metadata_path = dir.join("metadata").join(domain);

        let mut metadata: DomainMetadata =
            if let Ok(metadata_file) = tokio::fs::File::open(&metadata_path).await {
                let metadata_file = metadata_file.into_std().await;

                serde_json::from_reader(metadata_file)?
            } else {
                BTreeMap::new()
            };

        let mut files = fs_err::read_dir(&archive_path)?
            .flatten()
            .filter_map(|entry| {
                if entry.path().extension().map(|v| v.to_str()) != Some(Some("zst")) {
                    return Some(entry.path());
                }
                None
            })
            .collect::<Vec<_>>();

        if files.is_empty() {
            let file = new_archive_file(&archive_path, &metadata_path, metadata).await?;
            domains_map.insert(domain.to_owned(), file);

            return Ok(());
        }

        files.sort();

        let last_i = files.len() - 1;

        for (i, path) in files.iter().enumerate() {
            let file = fs_err::File::open(path)?;
            let size = file.metadata()?.len();
            let reader = std::io::BufReader::new(&file);
            let count = reader.lines().count();
            let start = file
                .path()
                .file_name()
                .and_then(|n| n.to_str().map(|n| UtcDateTime::parse(n, &LOG_FILE_FORMAT)))
                .unwrap_or(Ok(UtcDateTime::now()))?;

            if let Some(file_name) = path.file_name()
                && let Some(file_name) = file_name.to_str()
            {
                if i == last_i {
                    let metadata_file = tokio::fs::File::create(&metadata_path).await?;
                    let mut metadata_file = metadata_file.into_std().await;
                    serde_json::to_writer(&mut metadata_file, &metadata)?;
                    metadata_file.flush()?;

                    metadata.insert(
                        file_name.to_string(),
                        LogFileMetadata {
                            name: file_name.to_string(),
                            lines: count,
                            size,
                            start: start.unix_timestamp(),
                            end: None,
                        },
                    );

                    sync_metadata(&metadata_path, &mut metadata).await?;

                    domains_map.insert(
                        domain.to_owned(),
                        (path.clone(), count, start, metadata.clone()),
                    );
                } else {
                    compress_archive_file(
                        log_size,
                        path,
                        count,
                        &mut metadata,
                        file_name,
                        size,
                        &archive_path,
                    )
                    .await?;
                }
            }
        }

        for (i, path) in files.iter().enumerate() {
            if i != last_i {
                fs_err::remove_file(path)?;
            }
        }

        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn new(
        dir: PathBuf,
        api_domain: String,

        sync_interval: (u64, u64),
        max_ttl_days: u16,
        max_log_line_count: usize,
        max_log_file_size: u64,
        max_log_file_duration_min: u16,

        server_span: Option<Span>,
        log_size: bool,

        mut domains: BTreeSet<String>,
    ) -> anyhow::Result<Self> {
        let span = if let Some(span) = server_span {
            span.in_scope(|| info_span!("monitor"))
        } else {
            info_span!("monitor")
        };

        let cursor_path = dir.join("cursor");
        fs_err::create_dir_all(&cursor_path)?;

        let metadata_path = dir.join("metadata");
        fs_err::create_dir_all(&metadata_path)?;

        let file_cursor_path = cursor_path.join("file");
        let file_cursor = match fs_err::read(&file_cursor_path) {
            Ok(file) => Some(dir.join("files").join(std::str::from_utf8(&file)?)),
            Err(_) => None,
        };

        let line_cursor_path = cursor_path.join("line");
        let line_cursor = match fs_err::read(&line_cursor_path) {
            Ok(file) => std::str::from_utf8(&file)?.parse::<usize>()?,
            Err(_) => 0,
        };

        let mut domains_map = HashMap::new();
        domains.insert("root".into());

        for domain in &domains {
            Self::setup_for_domain(&dir, &mut domains_map, domain, log_size).await?;
        }

        let system = System::new_all();

        Ok(OrdinaryMonitorService {
            span,
            dir,

            domains: Arc::new(RwLock::new(domains_map)),

            sync_interval,
            max_ttl_days,
            max_log_line_count,
            max_log_file_size,
            max_log_file_duration_min,

            cursors: Arc::new(Mutex::new((file_cursor, line_cursor))),

            api_domain,
            log_size,

            pid: Pid::from(std::process::id() as usize),
            system: Arc::new(Mutex::new(system)),
        })
    }

    #[instrument(skip(self), err)]
    pub async fn add(&self, domain: &str) -> anyhow::Result<()> {
        let mut domains_map = self.domains.write().await;
        Self::setup_for_domain(&self.dir, &mut domains_map, domain, self.log_size).await?;

        Ok(())
    }

    #[instrument(skip_all, err)]
    pub async fn metadata(&self, domain: &str) -> anyhow::Result<Vec<LogFileMetadata>> {
        let lock = self.domains.read().await;

        if let Some((_, _, _, metadata)) = lock.get(domain) {
            Ok(metadata.values().cloned().collect::<Vec<_>>())
        } else {
            Ok(vec![])
        }
    }

    #[allow(clippy::ref_option)]
    #[instrument(name = "files", skip_all, err)]
    pub async fn file(
        &self,
        domain: &str,
        file_name: &str,
        cursor: &Option<u32>,
    ) -> anyhow::Result<FileResult> {
        if let Some(file_name) = Path::new(file_name).file_name() {
            let mut file_path = self.dir.join("archive").join(domain).join(file_name);

            if let Some((file, ..)) = self.domains.read().await.get(domain)
                && file.file_name() == file_path.file_name()
            {
                let file = tokio::fs::File::open(file_path).await?;
                let mut lines = tokio::io::BufReader::new(file).lines();

                if let Some(cursor) = cursor {
                    let mut cursor = *cursor;

                    while cursor > 0 {
                        lines.next_line().await?;
                        cursor -= 1;
                    }
                }

                let mut out_buf = bytes::BytesMut::new();

                while let Some(line) = lines.next_line().await? {
                    writeln!(&mut out_buf, "{line}")?;
                }

                return Ok(FileResult::Bytes(out_buf.into()));
            }

            file_path.add_extension("zst");
            let file = tokio::fs::File::open(&file_path).await?;

            if let Some(cursor) = cursor {
                let mut src_reader = ZstdDecoder::new(tokio::io::BufReader::new(file));
                let mut src_buf = vec![];
                src_reader.read_to_end(&mut src_buf).await?;
                src_reader.shutdown().await?;

                let mut lines = std::io::BufReader::new(src_buf.as_slice()).lines();
                let mut out_buf = bytes::BytesMut::new();

                if let Some(line) = lines.nth(*cursor as usize) {
                    writeln!(&mut out_buf, "{}", line?)?;
                }

                for line in lines {
                    writeln!(&mut out_buf, "{}", line?)?;
                }

                return Ok(FileResult::Bytes(out_buf.into()));
            }

            Ok(FileResult::File(file))
        } else {
            tracing::error!(%file_name, "invalid");
            bail!("no file name");
        }
    }

    #[instrument(skip_all, err)]
    #[allow(
        clippy::type_complexity,
        clippy::too_many_lines,
        clippy::too_many_arguments
    )]
    async fn sync(
        dir: &Path,
        cursors_mutex: &Arc<Mutex<(Option<PathBuf>, usize)>>,
        api_domain: &String,
        domains: &Arc<RwLock<DomainsMap>>,
        log_size: bool,
        system: &Arc<Mutex<System>>,
        pid: Pid,
        max_ttl_days: u16,
        max_log_line_count: usize,
        max_log_file_size: u64,
        max_log_file_duration_min: u16,
    ) -> anyhow::Result<()> {
        Self::log_sys(system, pid).await;

        sync::sync(
            dir,
            cursors_mutex,
            api_domain,
            domains,
            log_size,
            max_ttl_days,
            max_log_line_count,
            max_log_file_size,
            max_log_file_duration_min,
        )
        .await
    }

    #[allow(clippy::cast_precision_loss)]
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

    #[allow(clippy::similar_names)]
    pub fn start(&self) -> anyhow::Result<tokio::task::JoinHandle<()>> {
        let sync_interval_s = self.sync_interval;
        let domains = self.domains.clone();
        let max_ttl_days = self.max_ttl_days;
        let max_log_line_count = self.max_log_line_count;
        let max_log_file_size = self.max_log_file_size;
        let max_log_file_duration_min = self.max_log_file_duration_min;

        let dir = self.dir.clone();

        let monitor_span = self.span.clone();

        let (mut sync_min, mut sync_max) = sync_interval_s;

        sync_min *= 1000;
        sync_max *= 1000;

        let cursors_clone = self.cursors.clone();

        let api_domain = self.api_domain.clone();
        let log_size = self.log_size;
        let system = self.system.clone();
        let pid = self.pid;

        let sync_handle = tokio::spawn(async move {
            loop {
                let sync_interval_ms = rand::random_range(sync_min..sync_max);

                if Duration::from_millis(sync_interval_ms) < MINIMUM_CPU_UPDATE_INTERVAL {
                    tokio::time::sleep(MINIMUM_CPU_UPDATE_INTERVAL).await;
                } else {
                    tokio::time::sleep(Duration::from_millis(sync_interval_ms)).await;
                }

                async {
                    match Self::sync(
                        &dir,
                        &cursors_clone,
                        &api_domain,
                        &domains,
                        log_size,
                        &system,
                        pid,
                        max_ttl_days,
                        max_log_line_count,
                        max_log_file_size,
                        max_log_file_duration_min,
                    )
                    .await
                    {
                        Ok(()) => {}
                        Err(err) => tracing::error!(%err),
                    }
                }
                .instrument(monitor_span.clone())
                .await;
            }
        });

        Ok(sync_handle)
    }
}
