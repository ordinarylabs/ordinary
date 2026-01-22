#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::missing_errors_doc)]

use chrono::SecondsFormat;
use parking_lot::{Mutex, RwLock};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::{
    error::Error,
    fmt::{Debug, Display},
    fs::File,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    sync::Arc,
    time::{Duration, SystemTime},
};
use tantivy::schema::Field;
use tantivy::{
    Document, Index, IndexReader, IndexWriter, TantivyDocument,
    directory::MmapDirectory,
    query::QueryParser,
    schema::{DateOptions, INDEXED, STORED, STRING, Schema, TEXT},
};
use tracing::{Span, instrument};

#[derive(Deserialize)]
struct LogSpan {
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

#[derive(Deserialize)]
struct LogLine {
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
    fn format(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Self::All => write!(f, "all"),
            Self::Count => write!(f, "count"),
            Self::Top => write!(f, "top"),
        }
    }
}

impl Display for QueryFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.format(f)
    }
}

impl Debug for QueryFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.format(f)
    }
}

pub struct Manager {
    span: Span,
    dir: PathBuf,
    schema: Schema,
    fields: Vec<Field>,

    index_interval: (u64, u64),
    max_ttl_days: u16,
    clean_interval: (u64, u64),

    root_index: Arc<(Index, IndexReader, QueryParser)>,

    #[allow(clippy::type_complexity)]
    domain_indexes: Arc<RwLock<BTreeMap<String, (Index, IndexReader, QueryParser)>>>,

    cursors: Arc<Mutex<(Option<PathBuf>, usize)>>,

    admin_domain: String,
}

impl Manager {
    pub fn new(
        dir: PathBuf,
        admin_domain: String,

        index_interval: (u64, u64),
        max_ttl_days: u16,
        clean_interval: (u64, u64),

        server_span: Option<Span>,
    ) -> Result<Self, Box<dyn Error>> {
        let span = if let Some(span) = server_span {
            span.in_scope(|| tracing::info_span!("monitor"))
        } else {
            tracing::info_span!("monitor")
        };

        let cursor_path = dir.join("cursor");

        let file_cursor_path = cursor_path.join("file");
        let file_cursor = match std::fs::read(&file_cursor_path) {
            Ok(file) => Some(dir.join(std::str::from_utf8(&file)?)),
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

        Ok(Manager {
            span,
            dir,
            schema,
            fields,

            index_interval,
            max_ttl_days,
            clean_interval,

            root_index: Arc::new((index, reader.try_into()?, query_parser)),

            domain_indexes: Arc::new(RwLock::new(BTreeMap::default())),
            cursors: Arc::new(Mutex::new((file_cursor, line_cursor))),

            admin_domain,
        })
    }

    #[instrument(skip(self), err)]
    pub fn add(&self, domain: String) -> Result<(), Box<dyn Error>> {
        let index_dir = self.dir.join("search").join(&domain);
        std::fs::create_dir_all(&index_dir)?;

        let dir = MmapDirectory::open(index_dir)?;
        let index = Index::open_or_create(dir, self.schema.clone())?;

        let reader = index
            .reader_builder()
            .reload_policy(tantivy::ReloadPolicy::OnCommitWithDelay);

        let query_parser = QueryParser::for_index(&index, self.fields.clone());

        let mut di = self.domain_indexes.write();
        di.insert(domain, (index, reader.try_into()?, query_parser));

        Ok(())
    }

    #[instrument(skip(self, domain, query, format, limit), err)]
    pub fn search(
        &self,
        domain: String,
        query: String,
        format: QueryFormat,
        limit: Option<usize>,
    ) -> Result<String, Box<dyn Error>> {
        if let Some(limit) = limit {
            tracing::info!(query, %format, limit);
        } else {
            tracing::info!(query, %format);
        }

        let di = self.domain_indexes.read();

        let index = if domain == "root" {
            Some(&*self.root_index)
        } else {
            di.get(&domain)
        };

        let mut out = String::new();

        if let Some((_, reader, parser)) = index {
            let query = parser.parse_query(&query)?;
            let searcher = reader.searcher();

            match format {
                QueryFormat::All => {
                    let docs = searcher.search(&*query, &tantivy::collector::DocSetCollector)?;

                    out.push('[');

                    tracing::info!(count = docs.len());
                    let last_i = docs.len() - 1;

                    for (i, doc_addr) in docs.iter().enumerate() {
                        let doc: TantivyDocument = searcher.doc(*doc_addr)?;
                        let line = doc.to_json(&self.schema);

                        out.push_str(&line);

                        if i < last_i {
                            out.push(',');
                        }
                    }

                    out.push(']');
                }
                QueryFormat::Count => {
                    let count = searcher.search(&*query, &tantivy::collector::Count)?;
                    out.clone_from(&count.to_string());
                }
                QueryFormat::Top => {
                    if let Some(limit) = limit {
                        let docs = searcher
                            .search(&*query, &tantivy::collector::TopDocs::with_limit(limit))?;

                        out.push('[');

                        tracing::info!(count = docs.len());
                        let last_i = docs.len() - 1;

                        for (i, (_, doc_addr)) in docs.iter().enumerate() {
                            let doc: TantivyDocument = searcher.doc(*doc_addr)?;
                            let line = doc.to_json(&self.schema);

                            out.push_str(&line);

                            if i < last_i {
                                out.push(',');
                            }
                        }

                        out.push(']');
                    }
                }
            }
        }

        drop(di);
        Ok(out)
    }

    #[instrument(
        skip(dir, cursors_mutex, root_index, domain_indexes, schema, admin_domain),
        err
    )]
    #[allow(clippy::type_complexity, clippy::too_many_lines)]
    fn index(
        dir: &PathBuf,
        cursors_mutex: &Arc<Mutex<(Option<PathBuf>, usize)>>,
        root_index: &Arc<(Index, IndexReader, QueryParser)>,
        domain_indexes: &Arc<RwLock<BTreeMap<String, (Index, IndexReader, QueryParser)>>>,
        schema: &Schema,
        admin_domain: &String,
    ) -> Result<(), Box<dyn Error>> {
        let mut lock = cursors_mutex.lock();

        let file_cursor = match &lock.0 {
            Some(fc) => fc,
            None => &dir.join("."),
        };

        let mut log_files = std::fs::read_dir(dir)?
            .map(|res| res.map(|e| e.path()))
            .collect::<Result<Vec<_>, std::io::Error>>()?;
        log_files.sort();

        let di = domain_indexes.read();

        let mut offset_map = BTreeMap::default();
        let mut file_handles = BTreeMap::default();

        for (domain, _) in di.iter() {
            offset_map.insert(domain, BTreeMap::default());
        }

        let mut root_writer: IndexWriter = root_index.0.writer(15_000_000)?;

        let mut last_log_file = file_cursor.clone();
        let mut last_log_line = lock.1;

        for log_file in log_files {
            if log_file < *file_cursor || log_file.is_dir() {
                continue;
            }

            tracing::info!(
                file = log_file
                    .file_name()
                    .unwrap_or(std::ffi::OsStr::new("NONE"))
                    .to_str()
                    .unwrap_or("NONE"),
                start_line = if log_file == *file_cursor {
                    last_log_line
                } else {
                    0
                },
                "indexing"
            );

            let file = File::open(&log_file)?;
            file_handles.insert(log_file.clone(), File::open(&log_file)?);

            let reader = BufReader::new(file);
            let mut lines = reader.lines();

            let i_offset = if log_file == *file_cursor {
                lines.nth(lock.1);

                lock.1 + 1
            } else {
                0
            };

            for (i, log, line) in lines.enumerate().filter_map(|(i, line)| {
                if let Ok(line) = line {
                    if let Ok(log) = serde_json::from_str::<LogLine>(&line) {
                        Some((i, log, line))
                    } else {
                        tracing::error!(log = line, "failed to parse");
                        None
                    }
                } else {
                    tracing::error!(line = i, "failed to read");
                    None
                }
            }) {
                let mut accounted_for = false;

                if let Some(spans) = log.spans {
                    for span in spans {
                        let domain = match span.name.as_str() {
                            "app" => span.domain,
                            "redirect" => span.host,
                            "tls" => span.sni,
                            _ => None,
                        };

                        if let Some(domain) = domain
                            && &domain != admin_domain
                            && let Some(offsets) = offset_map.get_mut(&domain)
                        {
                            let lines = offsets.entry(log_file.clone()).or_insert(vec![]);
                            lines.push(i + i_offset);

                            accounted_for = true;
                            break;
                        }
                    }
                }

                if !accounted_for {
                    root_writer.add_document(TantivyDocument::parse_json(schema, &line)?)?;
                }

                last_log_line = i + i_offset;
            }

            last_log_file = log_file;
        }

        root_writer.commit()?;
        root_writer.wait_merging_threads()?;

        tracing::info!(domain = "root", "indexed");

        for (domain, offsets) in offset_map {
            if let Some((index, _, _)) = di.get(domain) {
                let mut writer: IndexWriter = index.writer(15_000_000)?;

                for (path, line_ns) in &offsets {
                    if let Some(file) = file_handles.get(path) {
                        let reader = BufReader::new(file);
                        let mut lines = reader.lines();

                        let mut pos = 0;

                        for n in line_ns {
                            let next = n - pos;
                            pos = n + 1;

                            if let Some(line) = lines.nth(next)
                                && let Ok(line) = line
                            {
                                writer.add_document(TantivyDocument::parse_json(schema, &line)?)?;
                            }
                        }
                    }
                }

                writer.commit()?;
                writer.wait_merging_threads()?;

                tracing::info!(domain, "indexed");
            }
        }

        drop(di);

        let mut file_cursor = File::create(dir.join("cursor").join("file"))?;
        file_cursor.write_all(
            last_log_file
                .file_name()
                .expect("log file to have name")
                .to_str()
                .expect("log file name to str")
                .as_bytes(),
        )?;

        let mut line_cursor = File::create(dir.join("cursor").join("line"))?;
        line_cursor.write_all((last_log_line + 1).to_string().as_bytes())?;

        *lock = (Some(last_log_file), last_log_line + 1);
        drop(lock);

        Ok(())
    }

    #[instrument(skip(dir, file_cursor, root_index, domain_indexes, max_ttl_days), err)]
    #[allow(clippy::type_complexity)]
    fn clean(
        dir: &PathBuf,
        file_cursor: &Arc<Mutex<(Option<PathBuf>, usize)>>,
        root_index: &Arc<(Index, IndexReader, QueryParser)>,
        domain_indexes: &Arc<RwLock<BTreeMap<String, (Index, IndexReader, QueryParser)>>>,
        max_ttl_days: u16,
    ) -> Result<(), Box<dyn Error>> {
        let file_cursor = file_cursor.lock();

        if let Some(file_cursor) = &file_cursor.0 {
            let mut log_files = std::fs::read_dir(dir)?
                .map(|res| res.map(|e| e.path()))
                .collect::<Result<Vec<_>, std::io::Error>>()?;
            log_files.sort_by(|a, b| b.cmp(a));

            for log_file in log_files {
                if log_file < *file_cursor && !log_file.is_dir() {
                    // todo: roll up, compress, and back up log files

                    std::fs::remove_file(&log_file)?;
                    tracing::info!(
                        log_file = log_file
                            .file_name()
                            .unwrap_or(std::ffi::OsStr::new("NONE"))
                            .to_str()
                            .unwrap_or("NONE"),
                        "removed"
                    );
                }
            }
        }

        drop(file_cursor);

        let di = domain_indexes.read();

        let exp: i64 = SystemTime::now()
            .checked_sub(Duration::from_hours(u64::from(max_ttl_days) * 24))
            .expect("time to work")
            .duration_since(SystemTime::UNIX_EPOCH)?
            .as_secs()
            .cast_signed();

        if let Some(kill_on_or_before_dt) = chrono::DateTime::from_timestamp_secs(exp) {
            let kill_on_or_before =
                kill_on_or_before_dt.to_rfc3339_opts(SecondsFormat::Micros, true);

            let query_string =
                format!("timestamp:[1970-01-01T00:00:00.000000Z TO {kill_on_or_before}}}");

            let query = root_index.2.parse_query(&query_string)?;

            let mut writer: IndexWriter = root_index.0.writer(15_000_000)?;

            writer.garbage_collect_files();

            writer.delete_query(query)?;

            writer.commit()?;
            writer.wait_merging_threads()?;

            let searcher = root_index.1.searcher();
            let ct = searcher.num_docs();

            tracing::info!(ct, domain = "root", "remaining");

            for (domain, (index, reader, parser)) in di.iter() {
                let query = parser.parse_query(&query_string)?;

                let mut writer: IndexWriter = index.writer(15_000_000)?;

                writer.garbage_collect_files();

                writer.delete_query(query)?;

                writer.commit()?;
                writer.wait_merging_threads()?;

                let searcher = reader.searcher();
                let ct = searcher.num_docs();

                tracing::info!(ct, domain, "remaining");
            }
        }

        Ok(())
    }

    #[allow(clippy::similar_names)]
    pub fn start(
        &self,
    ) -> Result<(std::thread::JoinHandle<()>, std::thread::JoinHandle<()>), Box<dyn Error>> {
        let cursor_path = self.dir.join("cursor");
        std::fs::create_dir_all(&cursor_path)?;

        let index_interval_s = self.index_interval;
        let clean_interval_s = self.clean_interval;

        let max_ttl_days = self.max_ttl_days;

        let dir = self.dir.clone();
        let dir_clone = dir.clone();
        let domain_indexes = self.domain_indexes.clone();
        let domain_indexes_clone = domain_indexes.clone();

        let monitor_span = self.span.clone();
        let monitor_span_clone = monitor_span.clone();

        let (mut index_min, mut index_max) = index_interval_s;

        index_min *= 1000;
        index_max *= 1000;

        let cursors_clone = self.cursors.clone();
        let cursors_clone2 = self.cursors.clone();

        let schema = self.schema.clone();
        let root_index = self.root_index.clone();
        let root_index_clone = self.root_index.clone();
        let admin_domain = self.admin_domain.clone();

        let index_handle = std::thread::spawn(move || {
            loop {
                let index_interval_ms = rand::random_range(index_min..index_max);

                std::thread::sleep(Duration::from_millis(index_interval_ms));

                monitor_span.in_scope(|| {
                    match Self::index(
                        &dir,
                        &cursors_clone,
                        &root_index,
                        &domain_indexes,
                        &schema,
                        &admin_domain,
                    ) {
                        Ok(()) => {}
                        Err(err) => tracing::error!(%err),
                    }
                });
            }
        });

        let (mut clean_min, mut clean_max) = clean_interval_s;

        clean_min *= 1000;
        clean_max *= 1000;

        let clean_handle = std::thread::spawn(move || {
            loop {
                let clean_interval_ms = rand::random_range(clean_min..clean_max);

                std::thread::sleep(Duration::from_millis(clean_interval_ms));

                monitor_span_clone.in_scope(|| {
                    match Self::clean(
                        &dir_clone,
                        &cursors_clone2,
                        &root_index_clone,
                        &domain_indexes_clone,
                        max_ttl_days,
                    ) {
                        Ok(()) => {}
                        Err(err) => tracing::error!(%err),
                    }
                });
            }
        });

        Ok((index_handle, clean_handle))
    }
}
