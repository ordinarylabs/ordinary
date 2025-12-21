#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::missing_errors_doc)]

use parking_lot::RwLock;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    error::Error,
    fmt::{Debug, Display},
    fs::File,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process,
    sync::Arc,
    time::{Duration, SystemTime},
};
use tantivy::{
    directory::MmapDirectory, query::QueryParser, schema::{DateOptions, Schema, INDEXED, STORED, STRING, TEXT}, Document, Index,
    IndexReader,
    IndexWriter,
    TantivyDocument,
};
use tokio::task::JoinHandle;
use tracing::{instrument, Span};

#[derive(Deserialize)]
struct LogSpan {
    // name: String,

    // env: Option<String>,
    domain: Option<String>,
    // id: Option<String>,

    // i: Option<u8>,
    // nm: Option<String>,

    // trigger: Option<String>,

    // flavor: Option<String>,
}

// #[derive(Deserialize)]
// struct LogFields {
// message: Option<String>,

// ip: Option<String>,
// version: Option<String>,
// method: Option<String>,
// uri: Option<String>,
// headers: Option<String>,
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

    // todo: needs more than just static interval,
    // todo: but this gets *something* for now.
    index_interval_s: u64,
    max_ttl_days: u16,
    max_lines: u32,
    cleanup_interval_s: u64,

    #[allow(clippy::type_complexity)]
    domain_indexes: Arc<RwLock<BTreeMap<String, (Schema, Index, IndexReader, QueryParser)>>>,
}

impl Manager {
    pub fn new(
        dir: PathBuf,

        index_interval_s: u64,
        max_ttl_days: u16,
        max_lines: u32,
        cleanup_interval_s: u64,
    ) -> Result<Self, Box<dyn Error>> {
        let start = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)?
            .as_millis();

        let span = tracing::info_span!("monitor", start, pid = process::id());

        Ok(Manager {
            span,
            dir,

            index_interval_s,
            max_ttl_days,
            max_lines,
            cleanup_interval_s,

            domain_indexes: Arc::new(RwLock::new(BTreeMap::new())),
        })
    }

    #[instrument(skip(self), err)]
    pub fn add(&self, domain: String) -> Result<(), Box<dyn Error>> {
        let mut schema_builder = Schema::builder();

        let ts_opts = DateOptions::from(INDEXED)
            .set_stored()
            .set_fast()
            .set_precision(tantivy::schema::DateTimePrecision::Microseconds);

        let timestamp = schema_builder.add_date_field("timestamp", ts_opts);
        let level = schema_builder.add_text_field("level", STRING | STORED);
        let fields = schema_builder.add_json_field("fields", TEXT | STORED);
        let spans = schema_builder.add_json_field("spans", TEXT | STORED);

        let schema = schema_builder.build();

        let index_dir = self.dir.join("search").join(&domain);
        std::fs::create_dir_all(&index_dir)?;

        let dir = MmapDirectory::open(index_dir)?;
        let index = Index::open_or_create(dir, schema.clone())?;

        let reader = index
            .reader_builder()
            .reload_policy(tantivy::ReloadPolicy::OnCommitWithDelay);

        let query_parser = QueryParser::for_index(&index, vec![timestamp, level, fields, spans]);

        let mut di = self.domain_indexes.write();
        di.insert(domain, (schema, index, reader.try_into()?, query_parser));

        Ok(())
    }

    // todo: include parameter for app/admin/root logs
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
        let mut out = String::new();

        if let Some((schema, _, reader, parser)) = di.get(&domain) {
            let query = parser.parse_query(&query)?;
            let searcher = reader.searcher();

            match format {
                QueryFormat::All => {
                    let docs = searcher.search(&*query, &tantivy::collector::DocSetCollector)?;

                    let mut lines = vec![];
                    tracing::info!(count = docs.len());

                    for doc_addr in docs {
                        let doc: TantivyDocument = searcher.doc(doc_addr)?;
                        let line = doc.to_json(schema);
                        lines.push(line);
                    }

                    out = format!("[{}]", lines.join(","));
                }
                QueryFormat::Count => {
                    let count = searcher.search(&*query, &tantivy::collector::Count)?;

                    out = count.to_string();
                }
                QueryFormat::Top => {
                    if let Some(limit) = limit {
                        let docs = searcher
                            .search(&*query, &tantivy::collector::TopDocs::with_limit(limit))?;

                        let mut lines = vec![];
                        tracing::info!(count = docs.len());

                        for (_, doc_addr) in docs {
                            let doc: TantivyDocument = searcher.doc(doc_addr)?;
                            let line = doc.to_json(schema);
                            lines.push(line);
                        }

                        out = format!("[{}]", lines.join(","));
                    }
                }
            }
        }

        Ok(out)
    }

    #[instrument(skip(dir, domain_indexes), err)]
    #[allow(clippy::type_complexity)]
    fn index(
        dir: &PathBuf,
        domain_indexes: &Arc<RwLock<BTreeMap<String, (Schema, Index, IndexReader, QueryParser)>>>,
    ) -> Result<(), Box<dyn Error>> {
        let cursor_path = dir.join("cursor");

        let file_cursor_path = cursor_path.join("file");
        let file_cursor = match std::fs::read(&file_cursor_path) {
            Ok(file) => dir.join(std::str::from_utf8(&file)?),
            Err(_) => dir.join("."),
        };

        let line_cursor_path = cursor_path.join("line");
        let line_cursor = match std::fs::read(&line_cursor_path) {
            Ok(file) => std::str::from_utf8(&file)?.parse::<usize>()?,
            Err(_) => 0,
        };

        let mut log_files = std::fs::read_dir(dir)?
            .map(|res| res.map(|e| e.path()))
            .collect::<Result<Vec<_>, std::io::Error>>()?;
        log_files.sort();

        let di = domain_indexes.read();

        let mut writer_map = BTreeMap::new();

        for (domain, (schema, index, _, _)) in di.iter() {
            let writer: IndexWriter = index.writer(15_000_000)?;

            writer_map.insert(domain, (schema, writer));
        }

        let mut last_log_file = file_cursor.clone();
        let mut last_log_line = line_cursor;

        for log_file in log_files {
            if log_file < *file_cursor || log_file.is_dir() {
                continue;
            }

            let file = File::open(&log_file)?;

            let reader = BufReader::new(file);

            for (i, line) in reader.lines().enumerate() {
                if log_file == *file_cursor && i < line_cursor {
                    continue;
                }

                let line = line?;
                let log = serde_json::from_str::<LogLine>(&line)?;

                let mut log_domain = String::new();

                if let Some(spans) = log.spans {
                    for span in spans {
                        if let Some(domain) = span.domain {
                            log_domain = domain;
                            break;
                        }
                    }
                }

                if let Some((schema, writer)) = writer_map.get(&log_domain) {
                    let doc = TantivyDocument::parse_json(schema, &line)?;

                    writer.add_document(doc)?;
                }

                last_log_line = i;
            }

            last_log_file = log_file;
        }

        let mut file_cursor = File::create(&file_cursor_path)?;
        file_cursor.write_all(
            last_log_file
                .file_name()
                .expect("log file to have name")
                .to_str()
                .expect("log file name to str")
                .as_bytes(),
        )?;

        let mut line_cursor = File::create(&line_cursor_path)?;
        line_cursor.write_all((last_log_line + 1).to_string().as_bytes())?;

        for (domain, (_, mut writer)) in writer_map {
            writer.commit()?;
            tracing::info!(domain);
        }

        Ok(())
    }

    #[instrument(skip(_dir, _domain_indexes, max_lines, max_ttl_days), err)]
    #[allow(clippy::type_complexity)]
    fn cleanup(
        _dir: &PathBuf,
        _domain_indexes: &Arc<RwLock<BTreeMap<String, (Schema, Index, IndexReader, QueryParser)>>>,
        max_lines: u32,
        max_ttl_days: u16,
    ) -> Result<(), Box<dyn Error>> {
        tracing::info!(max_lines, max_ttl_days, "todo: cleanup");

        Ok(())
    }

    pub fn start(&self) -> Result<(JoinHandle<()>, JoinHandle<()>), Box<dyn Error>> {
        let cursor_path = self.dir.join("cursor");
        std::fs::create_dir_all(&cursor_path)?;

        let index_interval_s = self.index_interval_s;
        let cleanup_interval_s = self.cleanup_interval_s;

        let max_lines = self.max_lines;
        let max_ttl_days = self.max_ttl_days;

        let dir = self.dir.clone();
        let dir_clone = dir.clone();
        let domain_indexes = self.domain_indexes.clone();
        let domain_indexes_clone = domain_indexes.clone();

        let monitor_span = self.span.clone();
        let monitor_span_clone = monitor_span.clone();

        let index_handle = tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(index_interval_s)).await;

                monitor_span.in_scope(|| match Self::index(&dir, &domain_indexes) {
                    Ok(()) => {}
                    Err(err) => tracing::error!(%err),
                });
            }
        });

        let cleanup_handle = tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(cleanup_interval_s)).await;

                monitor_span_clone.in_scope(|| {
                    match Self::cleanup(&dir_clone, &domain_indexes_clone, max_lines, max_ttl_days)
                    {
                        Ok(()) => {}
                        Err(err) => tracing::error!(%err),
                    }
                });
            }
        });

        Ok((index_handle, cleanup_handle))
    }
}
