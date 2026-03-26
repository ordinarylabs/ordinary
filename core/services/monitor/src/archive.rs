// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use fs_err::File;
use std::path::Path;
use tracing::instrument;

#[instrument(skip(dir, log_size, domain, file_lines, file_name, tmp_path,), err)]
pub fn archive(
    dir: &Path,
    log_size: bool,
    domain: &str,
    file_lines: i32,
    file_name: &str,
    tmp_path: &Path,
) -> anyhow::Result<()> {
    let mut dest_name: String;

    // todo: offer option to upload to object store instead
    let archive_file = {
        let mut j = 0;
        let file_name = file_name.to_owned();

        loop {
            dest_name = format!("{file_name}.{j}.zst");

            let archive_path = dir.join("archive").join(domain).join(&dest_name);

            if let Ok(file) = File::create_new(&archive_path) {
                break file;
            }

            j += 1;
        }
    };

    let mut encoder = zstd::Encoder::new(archive_file, 17)?;

    let mut tmp_file = File::open(tmp_path)?;

    let size = std::io::copy(&mut tmp_file, &mut encoder)?;
    let archive_file = encoder.finish()?;

    fs_err::remove_file(tmp_path)?;

    let compressed = archive_file.metadata()?.len();

    if log_size {
        tracing::info!(file = %dest_name, lines = file_lines, size.source = %bytesize::ByteSize(size).display().si_short(), size.compressed = %bytesize::ByteSize(compressed).display().si_short(), "archived");
    } else {
        tracing::info!(file = %dest_name, lines = file_lines, "archived");
    }
    Ok(())
}
