// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::{LogLine, archive};
use fs_err::File;
use hashbrown::HashMap;
use parking_lot::{Mutex, RwLock};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, LineWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tantivy::query::QueryParser;
use tantivy::schema::Schema;
use tantivy::{Index, IndexReader, IndexWriter, TantivyDocument};
use time::format_description;
use time::format_description::BorrowedFormatItem;
use tracing::instrument;

static TS_FORMAT: std::sync::LazyLock<Vec<BorrowedFormatItem<'static>>> =
    std::sync::LazyLock::new(|| {
        format_description::parse(
            "[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:6]Z",
        )
        .expect("failed to create format")
    });

#[instrument(
    skip(
        dir,
        cursors_mutex,
        domain_indexes,
        schema,
        api_domain,
        max_ttl_hours,
        log_size,
    ),
    err
)]
#[allow(clippy::type_complexity, clippy::too_many_lines)]
pub fn sync(
    dir: &Path,
    cursors_mutex: &Arc<Mutex<(Option<PathBuf>, usize)>>,
    domain_indexes: &Arc<RwLock<BTreeMap<String, (Index, Arc<IndexReader>, QueryParser)>>>,
    schema: &Schema,
    api_domain: &String,
    max_ttl_hours: u32,
    log_size: bool,
) -> anyhow::Result<()> {
    let del_on_or_before = (time::UtcDateTime::now()
        - time::Duration::days(i64::from(max_ttl_hours.cast_signed())))
    .format(&TS_FORMAT)?;

    let del_query_str = format!("timestamp:[1970-01-01T00:00:00.000000Z TO {del_on_or_before}}}");

    let mut lock = cursors_mutex.lock();

    let file_cursor = match &lock.0 {
        Some(fc) => fc,
        None => &dir.join("files"),
    };

    tracing::info!(
        cursor.file = %file_cursor.display(),
        cursor.line = lock.1,
        "syncing"
    );

    let mut log_files = fs_err::read_dir(dir.join("files"))?
        .map(|res| res.map(|e| e.path()))
        .collect::<anyhow::Result<Vec<_>, std::io::Error>>()?;
    log_files.sort();

    let domain_indexes = domain_indexes.read();

    let mut tmp_files: HashMap<String, HashMap<String, LineWriter<File>>> = HashMap::new();

    for (domain, _) in domain_indexes.iter() {
        tmp_files.insert(domain.clone(), HashMap::new());
    }

    let mut last_log_file = file_cursor.clone();
    let mut last_log_line = lock.1;

    let mut lines_added = 0;

    for log_file in &log_files {
        if log_file < file_cursor {
            continue;
        }

        let file_name = if let Some(name) = log_file.file_name()
            && let Some(name_str) = name.to_str()
        {
            name_str.to_string()
        } else {
            tracing::error!(file = %log_file.display(), "failed to get name");
            continue;
        };

        let start_line = if log_file == file_cursor { lock.1 } else { 0 };

        tracing::info!(
            file = %file_name,
            line = start_line,
            "start"
        );

        for (domain, _) in domain_indexes.iter() {
            if let Some(files) = tmp_files.get_mut(domain) {
                let tmp_path = dir.join("archive").join(domain).join(&file_name);

                match File::create(&tmp_path) {
                    Ok(tmp_file) => {
                        let lw = LineWriter::new(tmp_file);
                        files.insert(file_name.clone(), lw);
                    }
                    Err(err) => {
                        tracing::error!(%err);
                    }
                }
            }
        }

        let file = File::open(log_file)?;
        let reader = BufReader::new(file);
        let lines = reader.lines();

        for (i, line) in lines.enumerate() {
            let Ok(line) = line else {
                tracing::error!("failed to read line");
                continue;
            };

            let Ok(log) = serde_json::from_str::<LogLine>(&line) else {
                tracing::error!("failed to parse log");
                continue;
            };

            let mut log_domain = "root".to_string();

            if let Some(spans) = log.spans {
                for span in spans {
                    let domain = match span.name.as_str() {
                        "app" | "acme" | "system" => span.domain,
                        "redirect" => {
                            // todo: check a lookup to see if host is a CNAME to another domain
                            span.host
                        }
                        "tls" => span.sni,
                        _ => None,
                    };

                    if let Some(domain) = domain
                        && &domain != api_domain
                    {
                        log_domain = domain;
                        break;
                    }
                }
            }

            if let Some(files) = tmp_files.get_mut(&log_domain)
                && let Some(tmp_file) = files.get_mut(&file_name)
                && let Err(err) = writeln!(tmp_file, "{line}")
            {
                tracing::error!(%err);
            }

            last_log_line = i;
        }

        last_log_file.clone_from(log_file);
    }

    for (domain, (index, reader, query_parser)) in domain_indexes.iter() {
        let span = tracing::info_span!("system", domain = %domain);

        let res = span.in_scope(|| -> anyhow::Result<()> {
            if let Some(files) = tmp_files.get_mut(domain) {
                let mut writer: IndexWriter = index.writer(15_000_000)?;

                for (name, file) in files {
                    if let Err(err) = file.flush() {
                        tracing::error!(%err, "flush");
                    }

                    let mut file_lines = 0;

                    let file = match File::open(file.get_ref().path()) {
                        Ok(file) => file,
                        Err(err) => {
                            tracing::error!(%err);
                            continue;
                        }
                    };

                    let reader = BufReader::new(&file);
                    let lines = reader.lines();

                    for line in lines {
                        let line = match line {
                            Ok(l) => l,
                            Err(err) => {
                                tracing::error!(%err, "read line");
                                continue;
                            }
                        };

                        let json = match TantivyDocument::parse_json(schema, &line) {
                            Ok(json) => json,
                            Err(err) => {
                                tracing::error!(%err, "document parse");
                                continue;
                            }
                        };

                        match writer.add_document(json) {
                            Ok(_) => {
                                lines_added += 1;
                                file_lines += 1;
                            }
                            Err(err) => {
                                tracing::error!(%err, "document add");
                            }
                        }
                    }

                    if let Err(err) =
                        archive::archive(dir, log_size, domain, file_lines, name, file.path())
                    {
                        tracing::error!(%err);
                    }
                }

                let removed_lines = match query_parser.parse_query(&del_query_str) {
                    Ok(dq) => {
                        let searcher = reader.searcher();
                        let removed_lines = searcher.search(&dq, &tantivy::collector::Count)?;

                        writer.delete_query(dq)?;
                        removed_lines
                    }
                    Err(err) => {
                        tracing::error!(%err, "del query parse");
                        0
                    }
                };

                if let Err(err) = writer.commit() {
                    tracing::error!(%err, "commit");
                }

                writer.garbage_collect_files();
                writer.wait_merging_threads()?;

                let searcher = reader.searcher();
                let total = searcher.num_docs();

                tracing::info!(
                    added = lines_added,
                    removed = removed_lines,
                    total,
                    "indexed"
                );
            }

            Ok(())
        });

        if let Err(err) = res {
            span.in_scope(|| tracing::error!(%err));
        }
    }

    if let Ok(mut file_cursor) = File::create(dir.join("cursor").join("file"))
        && let Some(file_name) = last_log_file.file_name()
        && let Some(file_name_str) = file_name.to_str()
    {
        file_cursor.write_all(file_name_str.as_bytes())?;
    } else {
        tracing::error!("failed to write file cursor");
    }

    if let Ok(mut line_cursor) = File::create(dir.join("cursor").join("line")) {
        line_cursor.write_all((last_log_line + 1).to_string().as_bytes())?;
    } else {
        tracing::error!("failed to write line cursor");
    }

    for log_file in &log_files {
        if log_file < &last_log_file {
            fs_err::remove_file(log_file)?;
            tracing::info!(
                file = %log_file.display(),
                "removed"
            );
        }
    }

    *lock = (Some(last_log_file), last_log_line + 1);

    Ok(())
}
