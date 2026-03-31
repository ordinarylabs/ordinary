#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::missing_errors_doc)]

// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use std::fmt::Write;
pub(crate) mod archive;
mod sync;

use anyhow::anyhow;
use axum::BoxError;
use parking_lot::{Mutex, RwLock};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt::Formatter;
use std::path::Path;
use std::{
    fmt::{Debug, Display},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};
use sysinfo::{MINIMUM_CPU_UPDATE_INTERVAL, Pid, System};
use tantivy::schema::Field;
use tantivy::{
    Document, Index, IndexReader, TantivyDocument,
    directory::MmapDirectory,
    query::QueryParser,
    schema::{DateOptions, INDEXED, STORED, STRING, Schema, TEXT},
};
use tracing::{Span, info_span, instrument};
use utoipa::ToSchema;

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

#[derive(Deserialize, ToSchema)]
pub struct LogSpan {
    name: String,

    // env: Option<String>,
    // id: Option<String>,
    domain: Option<String>,
    host: Option<String>,
    sni: Option<String>,
    // ip: Option<String>,
    // path: Option<String>,
    // query: Option<String>,

    // i: Option<u8>,
    // nm: Option<String>,

    // trigger: Option<String>,

    // flavor: Option<String>,
}

// #[derive(Deserialize)]
// struct LogFields {
// message: Option<String>,

// headers: Option<String>,

// version: Option<String>,
// method: Option<String>,

// status: Option<u16>,

// token: Option<String>,

// ts: Option<String>,
// path: Option<String>,
// query: Option<String>,
// correlation: Option<String>,
// flags: Option<String>,
// }

#[derive(Deserialize, ToSchema)]
pub struct LogLine {
    // timestamp: String,
    // level: String,
    // fields: LogFields,
    spans: Option<Vec<LogSpan>>,
}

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

pub struct OrdinaryMonitor {
    span: Span,
    dir: PathBuf,
    schema: Schema,
    fields: Vec<Field>,

    sync_interval: (u64, u64),
    max_ttl_days: u16,

    #[allow(clippy::type_complexity)]
    domain_indexes: Arc<RwLock<BTreeMap<String, (Index, Arc<IndexReader>, QueryParser)>>>,

    cursors: Arc<Mutex<(Option<PathBuf>, usize)>>,

    api_domain: String,
    log_size: bool,

    pid: Pid,
    system: Arc<Mutex<System>>,
}

impl OrdinaryMonitor {
    pub fn new(
        dir: PathBuf,
        api_domain: String,

        sync_interval: (u64, u64),
        max_ttl_days: u16,

        server_span: Option<Span>,
        log_size: bool,
    ) -> anyhow::Result<Self> {
        let span = if let Some(span) = server_span {
            span.in_scope(|| info_span!("monitor"))
        } else {
            info_span!("monitor")
        };

        let cursor_path = dir.join("cursor");
        std::fs::create_dir_all(&cursor_path)?;

        let file_cursor_path = cursor_path.join("file");
        let file_cursor = match std::fs::read(&file_cursor_path) {
            Ok(file) => Some(dir.join("files").join(std::str::from_utf8(&file)?)),
            Err(_) => None,
        };

        let line_cursor_path = cursor_path.join("line");
        let line_cursor = match std::fs::read(&line_cursor_path) {
            Ok(file) => std::str::from_utf8(&file)?.parse::<usize>()?,
            Err(_) => 0,
        };

        let mut schema_builder = Schema::builder();

        let ts_opts = DateOptions::from(INDEXED)
            .set_stored()
            .set_fast()
            .set_precision(tantivy::schema::DateTimePrecision::Microseconds);

        let timestamp = schema_builder.add_date_field("timestamp", ts_opts);
        let level = schema_builder.add_text_field("level", STRING | STORED);
        let fields = schema_builder.add_json_field("fields", TEXT | STORED);
        let spans = schema_builder.add_json_field("spans", TEXT | STORED);

        let fields = vec![timestamp, level, fields, spans];

        let schema = schema_builder.build();

        let index_dir = dir.join("search").join("root");
        std::fs::create_dir_all(&index_dir)?;

        let mmap_dir = MmapDirectory::open(index_dir)?;
        let index = Index::open_or_create(mmap_dir, schema.clone())?;

        let reader = index
            .reader_builder()
            .reload_policy(tantivy::ReloadPolicy::OnCommitWithDelay);

        let query_parser = QueryParser::for_index(&index, fields.clone());

        let archive_path = dir.join("archive").join("root");
        std::fs::create_dir_all(&archive_path)?;

        let system = System::new_all();

        let mut domain_indexes = BTreeMap::default();
        domain_indexes.insert(
            "root".to_string(),
            (index, Arc::new(reader.try_into()?), query_parser),
        );

        Ok(OrdinaryMonitor {
            span,
            dir,
            schema,
            fields,

            sync_interval,
            max_ttl_days,

            domain_indexes: Arc::new(RwLock::new(domain_indexes)),
            cursors: Arc::new(Mutex::new((file_cursor, line_cursor))),

            api_domain,
            log_size,

            pid: Pid::from(std::process::id() as usize),
            system: Arc::new(Mutex::new(system)),
        })
    }

    #[instrument(skip(self), err)]
    pub fn add(&self, domain: String) -> anyhow::Result<()> {
        let index_dir = self.dir.join("search").join(&domain);
        std::fs::create_dir_all(&index_dir)?;

        let cursor_path = self.dir.join("archive").join(&domain);
        std::fs::create_dir_all(&cursor_path)?;

        let dir = MmapDirectory::open(index_dir)?;
        let index = Index::open_or_create(dir, self.schema.clone())?;

        let reader = index
            .reader_builder()
            .reload_policy(tantivy::ReloadPolicy::OnCommitWithDelay);

        let query_parser = QueryParser::for_index(&index, self.fields.clone());

        let mut di = self.domain_indexes.write();
        di.insert(domain, (index, Arc::new(reader.try_into()?), query_parser));

        Ok(())
    }

    #[instrument(name = "search", skip(self, domain, query, format, limit), err)]
    pub fn search_all(
        &self,
        domain: &str,
        query: &str,
        format: &QueryFormat,
        limit: &Option<usize>,
    ) -> anyhow::Result<Vec<anyhow::Result<String, BoxError>>> {
        if let Some(limit) = limit {
            tracing::info!(query, %format, limit);
        } else {
            tracing::info!(query, %format);
        }

        let di = self.domain_indexes.read();
        let index = di.get(domain);

        if let Some((_, reader, parser)) = index {
            let query = parser.parse_query(query)?;
            let searcher = reader.searcher();

            let docs = searcher.search(&*query, &tantivy::collector::DocSetCollector)?;

            tracing::info!(ct = docs.len());

            let mut json = Vec::with_capacity(docs.len());

            for doc in &docs {
                // todo: stream these as processed instead of buffering all into `json`
                if let Ok(doc) = searcher.doc::<TantivyDocument>(*doc) {
                    let mut line = doc.to_json(&self.schema);

                    if writeln!(line).is_ok() {
                        json.push(Ok(line));
                    }
                }
            }

            return Ok(json);
        }

        Err(anyhow!("failed to search"))
    }

    #[instrument(name = "search", skip(self, domain, query, format, limit), err)]
    pub fn search_count(
        &self,
        domain: &str,
        query: &str,
        format: &QueryFormat,
        limit: &Option<usize>,
    ) -> anyhow::Result<usize> {
        if let Some(limit) = limit {
            tracing::info!(query, %format, limit);
        } else {
            tracing::info!(query, %format);
        }

        let di = self.domain_indexes.read();
        let index = di.get(domain);

        if let Some((_, reader, parser)) = index {
            let query = parser.parse_query(query)?;
            let searcher = reader.searcher();

            return Ok(searcher.search(&*query, &tantivy::collector::Count)?);
        }

        Err(anyhow!("failed to search"))
    }

    #[instrument(name = "search", skip(self, domain, query, format, limit), err)]
    pub fn search_top(
        &self,
        domain: &str,
        query: &str,
        format: &QueryFormat,
        limit: &Option<usize>,
    ) -> anyhow::Result<Vec<anyhow::Result<String, BoxError>>> {
        if let Some(limit) = limit {
            tracing::info!(query, %format, limit);
        } else {
            tracing::info!(query, %format);
        }

        let di = self.domain_indexes.read();
        let index = di.get(domain);

        if let Some((_, reader, parser)) = index {
            let query = parser.parse_query(query)?;
            let searcher = reader.searcher();

            if let Some(limit) = limit
                && limit > &0
            {
                let docs = searcher.search(
                    &*query,
                    &tantivy::collector::TopDocs::with_limit(*limit).order_by_score(),
                )?;

                tracing::info!(ct = docs.len());

                let mut json = Vec::with_capacity(docs.len());

                for (_, doc) in &docs {
                    // todo: stream these as processed instead of buffering all into `json`
                    if let Ok(doc) = searcher.doc::<TantivyDocument>(*doc) {
                        let mut line = doc.to_json(&self.schema);

                        if writeln!(line).is_ok() {
                            json.push(Ok(line));
                        }
                    }
                }

                return Ok(json);
            }
        }

        Err(anyhow!("failed to search"))
    }

    #[instrument(
        skip(
            dir,
            cursors_mutex,
            domain_indexes,
            schema,
            api_domain,
            max_ttl_hours,
            log_size,
            system,
            pid,
        ),
        err
    )]
    #[allow(
        clippy::type_complexity,
        clippy::too_many_lines,
        clippy::too_many_arguments
    )]
    fn sync(
        dir: &Path,
        cursors_mutex: &Arc<Mutex<(Option<PathBuf>, usize)>>,
        domain_indexes: &Arc<RwLock<BTreeMap<String, (Index, Arc<IndexReader>, QueryParser)>>>,
        schema: &Schema,
        api_domain: &String,
        max_ttl_hours: u32,
        log_size: bool,
        system: &Arc<Mutex<System>>,
        pid: Pid,
    ) -> anyhow::Result<()> {
        Self::log_sys(system, pid);
        sync::sync(
            dir,
            cursors_mutex,
            domain_indexes,
            schema,
            api_domain,
            max_ttl_hours,
            log_size,
        )
    }

    #[allow(clippy::cast_precision_loss)]
    fn log_sys(system: &Arc<Mutex<System>>, pid: Pid) {
        let mut sys = system.lock();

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
    pub fn start(&self) -> anyhow::Result<std::thread::JoinHandle<()>> {
        let sync_interval_s = self.sync_interval;
        let max_ttl_hours = u32::from(self.max_ttl_days * 24);

        let dir = self.dir.clone();
        let domain_indexes = self.domain_indexes.clone();

        let monitor_span = self.span.clone();

        let (mut sync_min, mut sync_max) = sync_interval_s;

        sync_min *= 1000;
        sync_max *= 1000;

        let cursors_clone = self.cursors.clone();

        let schema = self.schema.clone();
        let api_domain = self.api_domain.clone();
        let log_size = self.log_size;
        let system = self.system.clone();
        let pid = self.pid;

        let sync_handle = std::thread::spawn(move || {
            loop {
                let sync_interval_ms = rand::random_range(sync_min..sync_max);

                if Duration::from_millis(sync_interval_ms) < MINIMUM_CPU_UPDATE_INTERVAL {
                    std::thread::sleep(MINIMUM_CPU_UPDATE_INTERVAL);
                } else {
                    std::thread::sleep(Duration::from_millis(sync_interval_ms));
                }

                monitor_span.in_scope(|| {
                    match Self::sync(
                        &dir,
                        &cursors_clone,
                        &domain_indexes,
                        &schema,
                        &api_domain,
                        max_ttl_hours,
                        log_size,
                        &system,
                        pid,
                    ) {
                        Ok(()) => {}
                        Err(err) => tracing::error!(%err),
                    }
                });
            }
        });

        Ok(sync_handle)
    }
}
