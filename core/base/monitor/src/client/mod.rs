// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

mod sqlite;

use crate::LogFileMetadata;
use anyhow::bail;
use fs_err::{File, read_to_string};
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::Value;
use std::env::home_dir;
use std::fmt::{Debug, Display, Formatter, Write};
use std::io;
use std::io::{BufRead, BufReader, Seek, SeekFrom, Write as W};
use std::path::PathBuf;
use tantivy::directory::MmapDirectory;
use tantivy::query::QueryParser;
use tantivy::schema::{DateOptions, FAST, INDEXED, STORED, STRING, Schema, TEXT};
use tantivy::{Document, Index, IndexReader, IndexWriter, TantivyDocument};
use time::UtcDateTime;
use time::format_description::BorrowedFormatItem;
use time::macros::format_description;
use tracing::instrument;

#[derive(Deserialize)]
struct TantivyResultEvent {
    id: [String; 1],
    ts: [String; 1],
    lvl: [String; 1],
    file: [String; 1],
    spn: [Value; 1],
    fld: [Value; 1],
}

static TS_FORMAT: &[BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:6]Z");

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

pub enum IndexDbs {
    Tantivy,
}

struct TantivyParts {
    index: Index,
    reader: IndexReader,
    parser: QueryParser,
    schema: Schema,
}

pub struct OrdinaryMonitorClient {
    logs_dir: PathBuf,
    tantivy: Option<TantivyParts>,
}

impl OrdinaryMonitorClient {
    #[allow(clippy::missing_panics_doc)]
    pub fn new(domain: &str, index_dbs: Vec<IndexDbs>) -> anyhow::Result<Self> {
        let logs_dir = home_dir()
            .expect("home dir doesn't exist")
            .join("../../../../../.ordinary")
            .join("logs")
            .join(domain);

        let file_dir = logs_dir.join("files");
        std::fs::create_dir_all(&file_dir)?;

        let mut use_tantivy = false;

        for db in index_dbs {
            match db {
                IndexDbs::Tantivy => use_tantivy = true,
            }
        }

        let tantivy_parts = if use_tantivy {
            let tantivy_dir = logs_dir.join("tantivy");
            std::fs::create_dir_all(&tantivy_dir)?;

            let mut schema_builder = Schema::builder();

            let ts_opts = DateOptions::from(INDEXED)
                .set_stored()
                .set_fast()
                .set_precision(tantivy::schema::DateTimePrecision::Microseconds);

            let file = schema_builder.add_text_field("file", STRING | STORED | FAST);
            let id = schema_builder.add_text_field("id", STRING | STORED | FAST);
            let timestamp = schema_builder.add_date_field("ts", ts_opts);
            let level = schema_builder.add_text_field("lvl", STRING | STORED);
            let fields = schema_builder.add_json_field("fld", TEXT | STORED);
            let spans = schema_builder.add_json_field("spn", TEXT | STORED);

            let fields = vec![file, id, timestamp, level, fields, spans];
            let schema = schema_builder.build();

            let mmap_dir = MmapDirectory::open(tantivy_dir)?;
            let index = Index::open_or_create(mmap_dir, schema.clone())?;

            let reader = index
                .reader_builder()
                .reload_policy(tantivy::ReloadPolicy::OnCommitWithDelay);

            let parser = QueryParser::for_index(&index, fields);

            Some(TantivyParts {
                index,
                reader: reader.try_into()?,
                parser,
                schema,
            })
        } else {
            None
        };

        Ok(Self {
            logs_dir,
            tantivy: tantivy_parts,
        })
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
        cursor: &Option<u64>,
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

    #[allow(clippy::ref_option)]
    #[instrument(name = "search:index", skip_all, err)]
    pub fn tantivy_index(
        &self,
        name: &str,
        cursor: &Option<u64>,
        force: bool,
    ) -> anyhow::Result<()> {
        if cursor.is_some() && force {
            bail!("cannot set 'force' and 'cursor' at the same time");
        }

        if let Some(tantivy) = &self.tantivy {
            let file_path = self.logs_dir.join("files").join(name);

            let file = File::open(&file_path)?;
            let mut reader = BufReader::new(file);

            if let Some(c) = cursor {
                reader.seek(SeekFrom::Start(*c))?;
            }

            let lines = reader.lines();

            // todo: reuse writer
            let mut writer: IndexWriter = tantivy.index.writer(15_000_000)?;
            let mut count = 0;

            if force {
                let delete_query = format!("file:'{name}'");
                let dq = tantivy.parser.parse_query(&delete_query)?;

                writer.delete_query(dq)?;
            }

            for line in lines {
                let line = line?;

                let mut parsed = simd_json::from_slice::<serde_json::Map<String, Value>>(
                    &mut line.into_bytes()[..],
                )?;
                parsed.insert("file".to_string(), Value::String(name.to_string()));

                let line = simd_json::to_string(&parsed)?;

                let json = match TantivyDocument::parse_json(&tantivy.schema, &line) {
                    Ok(json) => json,
                    Err(err) => {
                        tracing::error!(file = %name, %line, %err, "document parse");
                        continue;
                    }
                };

                writer.add_document(json)?;
                count += 1;
            }

            writer.commit()?;
            writer.garbage_collect_files();
            writer.wait_merging_threads()?;

            tracing::info!(file = %name, lines = count, "indexed");
        }

        Ok(())
    }

    #[allow(clippy::ref_option)]
    #[instrument(name = "search:all", skip_all, err)]
    pub fn tantivy_search_all(&self, query: &str) -> anyhow::Result<String> {
        if let Some(tantivy) = &self.tantivy {
            let query = tantivy.parser.parse_query(query)?;
            let searcher = tantivy.reader.searcher();

            let docs = searcher.search(&*query, &tantivy::collector::DocSetCollector)?;
            tracing::info!(count = docs.len());

            let mut jsonl = String::new();

            for doc in &docs {
                if let Ok(doc) = searcher.doc::<TantivyDocument>(*doc) {
                    let json = doc.to_json(&tantivy.schema);
                    let line = Self::process_tantivy_result(json)?;

                    writeln!(&mut jsonl, "{line}")?;
                }
            }

            return Ok(jsonl);
        }

        bail!("failed to search")
    }

    #[allow(clippy::ref_option)]
    #[instrument(name = "search:count", skip_all, err)]
    pub fn tantivy_search_count(&self, query: &str) -> anyhow::Result<usize> {
        if let Some(tantivy) = &self.tantivy {
            let query = tantivy.parser.parse_query(query)?;
            let searcher = tantivy.reader.searcher();

            return Ok(searcher.search(&*query, &tantivy::collector::Count)?);
        }

        bail!("failed to search")
    }

    #[allow(clippy::ref_option)]
    #[instrument(name = "search:top", skip_all, err)]
    pub fn tantivy_search_top(&self, query: &str, limit: &Option<usize>) -> anyhow::Result<String> {
        if let Some(tantivy) = &self.tantivy {
            let query = tantivy.parser.parse_query(query)?;
            let searcher = tantivy.reader.searcher();

            if let Some(limit) = limit
                && limit > &0
            {
                let docs = searcher.search(
                    &*query,
                    &tantivy::collector::TopDocs::with_limit(*limit).order_by_score(),
                )?;
                tracing::info!(count = docs.len());

                let mut jsonl = String::new();

                for (_, doc) in &docs {
                    if let Ok(doc) = searcher.doc::<TantivyDocument>(*doc) {
                        let json = doc.to_json(&tantivy.schema);
                        let line = Self::process_tantivy_result(json)?;

                        writeln!(&mut jsonl, "{line}")?;
                    }
                }

                return Ok(jsonl);
            }
        }

        bail!("failed to search")
    }

    fn process_tantivy_result(line: String) -> anyhow::Result<String> {
        let mut map: serde_json::Map<String, Value> = serde_json::Map::new();
        let event = simd_json::from_slice::<TantivyResultEvent>(&mut line.into_bytes()[..])?;

        map.insert("id".to_string(), Value::String(event.id[0].clone()));
        map.insert("ts".to_string(), Value::String(event.ts[0].clone()));
        map.insert("lvl".to_string(), Value::String(event.lvl[0].clone()));
        map.insert("file".to_string(), Value::String(event.file[0].clone()));

        map.insert("spn".to_string(), event.spn[0].clone());
        map.insert("fld".to_string(), event.fld[0].clone());

        let line = simd_json::to_string(&map)?;
        Ok(line)
    }

    pub fn tantivy_cleanup(&self, max_ttl_hours: u32) -> anyhow::Result<()> {
        if let Some(tantivy) = &self.tantivy {
            let del_on_or_before = (UtcDateTime::now()
                - time::Duration::days(i64::from(max_ttl_hours.cast_signed())))
            .format(&TS_FORMAT)?;

            let del_query_str =
                format!("timestamp:[1970-01-01T00:00:00.000000Z TO {del_on_or_before}}}");
            let dq = tantivy.parser.parse_query(&del_query_str)?;

            let mut writer: IndexWriter = tantivy.index.writer(15_000_000)?;

            writer.delete_query(dq)?;
            writer.commit()?;
            writer.garbage_collect_files();
            writer.wait_merging_threads()?;
        }

        Ok(())
    }
}
