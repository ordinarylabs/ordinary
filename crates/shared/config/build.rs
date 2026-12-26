// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use std::process::Command;
use time::format_description::BorrowedFormatItem;
use time::macros::format_description;

pub static YMD: &[BorrowedFormatItem<'static>] = format_description!("[year]-[month]-[day]");

fn main() {
    println!("cargo::rustc-check-cfg=cfg(tracing_unstable)");

    if std::env::var("DOCS_RS").is_err() {
        let output = Command::new("git")
            .args(["rev-parse", "HEAD"])
            .output()
            .expect("git must be installed");

        let mut commit_hash =
            String::from_utf8(output.stdout).expect("git hash MUST be valid UTF-8");

        assert_eq!(
            commit_hash.trim_end().len(),
            40,
            "git commit hash MUST be 40 characters long"
        );
        commit_hash.truncate(10);

        let generated_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("generated");

        std::fs::create_dir_all(&generated_dir).expect("failed to create 'generated' dir");

        std::fs::write(generated_dir.join("commit"), commit_hash.as_bytes())
            .expect("failed to write commit hash");

        let build_date = time::UtcDateTime::now()
            .format(YMD)
            .expect("failed to format date");

        std::fs::write(generated_dir.join("date"), build_date.as_bytes())
            .expect("failed to write date");
    }
}
