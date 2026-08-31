// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use std::fs::{File, create_dir_all, remove_dir_all};
use std::io;
use std::path::{Path, PathBuf};
use time::format_description::BorrowedFormatItem;
use time::{Duration, UtcDateTime};

pub struct OrdinaryWriter {
    rotation_mins: u16,
    rotation_file_size: usize,
    date_format: &'static [BorrowedFormatItem<'static>],

    ttl_hours: u16,

    file: File,
    size: usize,
    cutoff: i128,
    dir: PathBuf,
    path: PathBuf,
}

impl OrdinaryWriter {
    pub fn new(
        logs_dir: &Path,
        domain: &str,
        ttl_hours: u16,
        rotation_mins: u16,
        rotation_file_size: usize,
        date_format: &'static [BorrowedFormatItem<'static>],
    ) -> anyhow::Result<Self> {
        let now = UtcDateTime::now();

        let dir = logs_dir.join(domain);
        create_dir_all(&dir)?;

        let mut files = dir
            .read_dir()?
            .flatten()
            .filter_map(|e| {
                let path = e.path();
                if let Some(ext) = path.extension()
                    && let Some(ext) = ext.to_str()
                    && ext == "zst"
                {
                    None
                } else {
                    Some(path)
                }
            })
            .collect::<Vec<_>>();

        files.sort();

        let (cutoff, file, path) = if let Some(path) = files.last()
            && let Some(name) = path.file_name()
            && let Some(name) = name.to_str()
        {
            let file = std::fs::OpenOptions::new().append(true).open(path)?;

            (
                UtcDateTime::parse(name, date_format)?
                    + Duration::minutes(i64::from(rotation_mins)),
                file,
                path.clone(),
            )
        } else {
            let path = dir.join(now.format(date_format)?);
            let file = File::create(&path)?;

            (
                now + Duration::minutes(i64::from(rotation_mins)),
                file,
                path,
            )
        };

        let size = usize::try_from(file.metadata()?.len())?;

        let writer = Self {
            rotation_mins,
            rotation_file_size,
            date_format,

            ttl_hours,

            file,
            size,
            cutoff: cutoff.unix_timestamp_nanos(),
            dir: dir.clone(),
            path,
        };

        writer.clean_up(now)?;
        Ok(writer)
    }

    pub fn erase(&mut self) -> anyhow::Result<()> {
        self.file = File::create("/tmp/ordinary")?;
        remove_dir_all(&self.dir)?;

        Ok(())
    }

    fn clean_up(&self, now: UtcDateTime) -> io::Result<()> {
        let entries = std::fs::read_dir(&self.dir)?;
        let ttl = now - Duration::hours(i64::from(self.ttl_hours));

        if let Ok(ttl_str) = ttl.format(&self.date_format) {
            let ttl_str = ttl_str.as_str();

            let filtered = entries.flatten().filter_map(|entry| {
                // todo: this deletes logs in the log file with a created date, which are newer than the file name
                // todo: another option might be to sort and then delete only up to the one just before the last
                // todo: that meets the `file_str < ttl_str` criteria.
                if let Some(file_str) = entry.file_name().to_str()
                    && file_str < ttl_str
                {
                    Some(self.dir.join(file_str))
                } else {
                    None
                }
            });

            for file_name in filtered {
                std::fs::remove_file(&file_name)?;
            }
        }
        Ok(())
    }
}

impl io::Write for OrdinaryWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let buf_len = buf.len();

        self.size += buf_len;
        self.file.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }

    fn write_all(&mut self, mut buf: &[u8]) -> io::Result<()> {
        let rotation_mins = self.rotation_mins;
        let rotation_file_size = self.rotation_file_size;
        let date_format = self.date_format;

        let unix_ts_nanos = if let Ok(bytes) = (&buf[..16]).try_into() {
            i128::from_be_bytes(bytes)
        } else {
            let now = UtcDateTime::now();
            now.unix_timestamp_nanos()
        };

        buf = &buf[16..];

        if unix_ts_nanos > self.cutoff || self.size + buf.len() > rotation_file_size {
            let now = UtcDateTime::from_unix_timestamp_nanos(unix_ts_nanos);

            if let Ok(now) = now
                && let Ok(new_date) = now.format(date_format)
            {
                self.file.flush()?;

                let mut source = File::open(&self.path)?;
                let compression_path = self.path.with_added_extension("zst");

                let mut encoder = {
                    let target = File::create(&compression_path)?;
                    zstd::Encoder::new(target, 17)?
                };

                io::copy(&mut source, &mut encoder)?;
                encoder.finish()?;

                let old_path = self.path.clone();
                let new_path = self.dir.join(&new_date);

                self.file = File::create(&new_path)?;
                self.size = 0;
                self.cutoff =
                    (now + Duration::minutes(i64::from(rotation_mins))).unix_timestamp_nanos();
                self.path = new_path;

                std::fs::remove_file(&old_path)?;

                self.clean_up(now)?;
            }
        }

        while !buf.is_empty() {
            match self.write(buf) {
                Ok(0) => {
                    return Err(io::ErrorKind::WriteZero.into());
                }
                Ok(n) => buf = &buf[n..],
                Err(e) => return Err(e),
            }
        }

        Ok(())
    }
}
