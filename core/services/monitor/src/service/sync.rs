// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::LogLine;
use crate::service::{DomainsMap, compress_archive_file, new_archive_file, sync_metadata};
use anyhow::bail;
use hashbrown::HashMap;
use std::io::{LineWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use time::{Duration, UtcDateTime};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
use tokio::sync::{Mutex, RwLock};
use tracing::{Instrument, instrument};

#[instrument(skip_all, err)]
#[allow(
    clippy::type_complexity,
    clippy::too_many_lines,
    clippy::too_many_arguments
)]
pub async fn sync(
    dir: &Path,
    cursors_mutex: &Arc<Mutex<(Option<PathBuf>, usize)>>,
    api_domain: &String,
    domains: &Arc<RwLock<DomainsMap>>,
    log_size: bool,
    max_ttl_days: u16,
    max_log_line_count: usize,
    max_log_file_size: u64,
    max_log_file_duration_min: u16,
) -> anyhow::Result<()> {
    let mut lock = cursors_mutex.lock().await;

    let file_cursor = match &lock.0 {
        Some(fc) => fc,
        None => &dir.join("files"),
    };

    tracing::info!(
        cursor.file = %file_cursor.display(),
        cursor.line = lock.1,
        "syncing"
    );

    let mut dir_res = tokio::fs::read_dir(dir.join("files")).await?;
    let mut log_files = vec![];

    while let Some(entry) = dir_res.next_entry().await? {
        log_files.push(entry.path());
    }

    log_files.sort();

    let mut domains = domains.write().await;
    let mut line_writers = HashMap::new();

    for (key, (path, _, _, _)) in domains.iter() {
        let file = tokio::fs::OpenOptions::new()
            .append(true)
            .open(path)
            .await?;
        let file = file.into_std().await;

        line_writers.insert(key.clone(), LineWriter::new(file));
    }

    let mut last_log_file = file_cursor.clone();
    let mut last_log_line = lock.1;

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

        let file = tokio::fs::File::open(log_file).await?;
        let reader = tokio::io::BufReader::new(file);
        let mut lines = reader.lines();

        let mut i = 0;

        while let Some(line) = lines.next_line().await? {
            if i < start_line {
                continue;
            }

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

            if let Some(file) = line_writers.get_mut(&log_domain)
                && let Some((_, count, _, _)) = domains.get_mut(&log_domain)
            {
                match writeln!(file, "{line}") {
                    Ok(()) => {
                        *count += 1;
                    }
                    Err(err) => {
                        tracing::error!(%err);
                    }
                }
            }

            last_log_line = i;
            i += 1;
        }

        last_log_file.clone_from(log_file);
    }

    let now = UtcDateTime::now();
    let Some(ttl_cutoff) = now.checked_sub(Duration::days(i64::from(max_ttl_days))) else {
        bail!("bad max_ttl_days {max_ttl_days}");
    };
    let ttl_cutoff_timestamp = ttl_cutoff.unix_timestamp();

    let mut updates = vec![];

    for (domain, (path, count, start, metadata)) in domains.iter_mut() {
        let archive_path = dir.join("archive").join(domain);
        let span = tracing::info_span!("system", domain = %domain);

        let mut meta_keys_to_remove = vec![];

        async {
            for (key, meta) in metadata.clone() {
                if let Some(end) = meta.end {
                    if end < ttl_cutoff_timestamp {
                        let file_path = archive_path.join(&meta.name);
                        if let Err(err) = tokio::fs::remove_file(file_path).await {
                            tracing::error!(%err);
                        } else {
                            meta_keys_to_remove.push(key.clone());
                            tracing::info!(file = %meta.name, "cleaned");
                        }
                    } else {
                        break;
                    }
                }
            }
        }
        .instrument(span)
        .await;

        for key in meta_keys_to_remove {
            metadata.remove(&key);
        }

        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };

        let Some(line_writer) = line_writers.get_mut(domain) else {
            continue;
        };

        let file_name = file_name.to_string();

        let span = tracing::info_span!("system", domain = %domain, file = %file_name);

        let res = async {
            line_writer.flush()?;

            if let Err(err) = line_writer.get_ref().flush() {
                if log_size {
                    let size = line_writer.get_ref().metadata()?.len();
                    tracing::error!(%err, lines = count, size.source = %bytesize::ByteSize(size).display().si_short(), "flush");
                } else {
                    tracing::error!(%err, lines = count, "flush");
                }
            } else {
                if log_size {
                    let size = line_writer.get_ref().metadata()?.len();
                    tracing::info!(lines = count, size.source = %bytesize::ByteSize(size).display().si_short(), "flush");
                } else {
                    tracing::info!(lines = count, "flush");
                }
            }


            let size = line_writer.get_ref().metadata()?.len();

            let cutoff = *start + Duration::minutes(i64::from(max_log_file_duration_min));
            let metadata_path = dir.join("metadata").join(domain);

            if *count > max_log_line_count || size > max_log_file_size || now > cutoff {
                compress_archive_file(log_size, path, *count, metadata, &file_name, size, &archive_path).await?;

                let archive_file = new_archive_file(&archive_path, &metadata_path, metadata.clone()).await?;
                updates.push((domain.clone(), archive_file, file_name.clone()));
            } else if let Some(file_metadata) = metadata.get_mut(&file_name) {
                file_metadata.lines = *count;
                file_metadata.size = size;
            }

            sync_metadata(&metadata_path, metadata).await?;
            tracing::info!("synced");

            anyhow::Ok(())
        }.instrument(span.clone()).await;

        span.in_scope(|| {
            if let Err(err) = res {
                tracing::error!(%err);
            }
        });
    }

    for (domain, file, cleanup_file) in updates {
        let cleanup_path = dir.join("archive").join(&domain).join(cleanup_file);

        domains.insert(domain, file);
        tokio::fs::remove_file(cleanup_path).await?;
    }

    if let Ok(mut file_cursor) = tokio::fs::File::create(dir.join("cursor").join("file")).await
        && let Some(file_name) = last_log_file.file_name()
        && let Some(file_name_str) = file_name.to_str()
    {
        file_cursor.write_all(file_name_str.as_bytes()).await?;
        file_cursor.flush().await?;
    } else {
        tracing::error!("failed to write file cursor");
    }

    if let Ok(mut line_cursor) = tokio::fs::File::create(dir.join("cursor").join("line")).await {
        line_cursor
            .write_all((last_log_line + 1).to_string().as_bytes())
            .await?;
        line_cursor.flush().await?;
    } else {
        tracing::error!("failed to write line cursor");
    }

    for log_file in &log_files {
        if log_file < &last_log_file {
            tokio::fs::remove_file(log_file).await?;
            tracing::info!(
                file = %log_file.display(),
                "removed"
            );
        }
    }

    *lock = (Some(last_log_file), last_log_line + 1);

    Ok(())
}
