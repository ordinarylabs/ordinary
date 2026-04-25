// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::{LOG_FILE_FORMAT, LogFileMetadata};
use anyhow::bail;
use fs_err::File;
use serde::Deserialize;
use std::env::home_dir;
use std::fmt::{Debug, Display, Formatter, Write};
use std::io::{BufRead, BufReader, Write as W};
use std::path::PathBuf;
use tantivy::directory::MmapDirectory;
use tantivy::query::QueryParser;
use tantivy::schema::{DateOptions, FAST, INDEXED, STORED, STRING, Schema, TEXT};
use tantivy::{Document, Index, IndexReader, IndexWriter, TantivyDocument};
use time::UtcDateTime;
use time::format_description::BorrowedFormatItem;
use time::macros::format_description;
use tracing::instrument;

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
            .join(".ordinary")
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
            let timestamp = schema_builder.add_date_field("timestamp", ts_opts);
            let level = schema_builder.add_text_field("level", STRING | STORED);
            let fields = schema_builder.add_json_field("fields", TEXT | STORED);
            let spans = schema_builder.add_json_field("spans", TEXT | STORED);

            let fields = vec![file, timestamp, level, fields, spans];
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

    #[instrument(skip_all, err)]
    pub fn metadata(&self) -> anyhow::Result<Vec<LogFileMetadata>> {
        let mut metadata = vec![];

        let dir_path = self.logs_dir.join("files");

        for entry in fs_err::read_dir(dir_path)? {
            let path = entry?.path();

            let file = File::open(&path)?;
            let size = file.metadata()?.len();
            let reader = BufReader::new(&file);
            let count = reader.lines().count();
            let start = file
                .path()
                .file_name()
                .and_then(|n| n.to_str().map(|n| UtcDateTime::parse(n, &LOG_FILE_FORMAT)))
                .unwrap_or(Ok(UtcDateTime::now()))?;

            if let Some(file_name) = path.file_name()
                && let Some(file_name) = file_name.to_str()
            {
                metadata.push(LogFileMetadata {
                    name: file_name.to_string(),
                    lines: count,
                    size,
                    start: start.unix_timestamp(),
                    end: None,
                });
            }
        }

        metadata.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(metadata)
    }

    pub fn should_refetch(
        &self,
        remote_metadata: &LogFileMetadata,
    ) -> anyhow::Result<(Option<usize>, bool)> {
        let dir_path = self.logs_dir.join("files");

        for entry in fs_err::read_dir(dir_path)? {
            let entry = entry?;

            if let Ok(file_name) = entry.file_name().into_string()
                && file_name == remote_metadata.name.as_str()
            {
                let file = File::open(entry.path())?;
                let reader = BufReader::new(&file);
                let lines = reader.lines().count();

                if remote_metadata.lines > lines {
                    return Ok((Some(lines), false));
                } else if remote_metadata.lines == lines
                    && file.metadata()?.len() != remote_metadata.size
                {
                    return Ok((Some(0), true));
                }

                return Ok((None, false));
            }
        }

        Ok((Some(0), false))
    }

    #[allow(clippy::ref_option)]
    #[instrument(name = "index", skip_all, err)]
    pub fn tantivy_index(
        &self,
        name: &str,
        cursor: &Option<usize>,
        force: bool,
    ) -> anyhow::Result<()> {
        if cursor.is_some() && force {
            bail!("cannot set 'force' and 'cursor' at the same time");
        }

        if let Some(tantivy) = &self.tantivy {
            let file_path = self.logs_dir.join("files").join(name);

            let file = File::open(&file_path)?;
            let reader = BufReader::new(file);
            let mut lines = reader.lines();

            if let Some(c) = cursor {
                lines.nth(*c);
            }

            let mut writer: IndexWriter = tantivy.index.writer(15_000_000)?;
            let mut count = 0;

            if force {
                let delete_query = format!("file:'{name}'");
                let dq = tantivy.parser.parse_query(&delete_query)?;

                writer.delete_query(dq)?;
            }

            for line in lines {
                let line = line?;

                let mut parsed =
                    serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&line)?;
                parsed.insert(
                    "file".to_string(),
                    serde_json::Value::String(name.to_string()),
                );

                let line = serde_json::to_string(&parsed)?;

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
    #[instrument(name = "search", skip_all, err)]
    pub fn tantivy_search_all(&self, query: &str) -> anyhow::Result<String> {
        if let Some(tantivy) = &self.tantivy {
            let query = tantivy.parser.parse_query(query)?;
            let searcher = tantivy.reader.searcher();

            let docs = searcher.search(&*query, &tantivy::collector::DocSetCollector)?;
            tracing::info!(count = docs.len());

            let mut jsonl = String::new();

            for doc in &docs {
                if let Ok(doc) = searcher.doc::<TantivyDocument>(*doc) {
                    let line = doc.to_json(&tantivy.schema);
                    writeln!(&mut jsonl, "{line}")?;
                }
            }

            return Ok(jsonl);
        }

        bail!("failed to search")
    }

    #[allow(clippy::ref_option)]
    #[instrument(name = "search", skip_all, err)]
    pub fn tantivy_search_count(&self, query: &str) -> anyhow::Result<usize> {
        if let Some(tantivy) = &self.tantivy {
            let query = tantivy.parser.parse_query(query)?;
            let searcher = tantivy.reader.searcher();

            return Ok(searcher.search(&*query, &tantivy::collector::Count)?);
        }

        bail!("failed to search")
    }

    #[allow(clippy::ref_option)]
    #[instrument(name = "search", skip_all, err)]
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
                        let line = doc.to_json(&tantivy.schema);
                        writeln!(&mut jsonl, "{line}")?;
                    }
                }

                return Ok(jsonl);
            }
        }

        bail!("failed to search")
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
