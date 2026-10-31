// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use std::process::Command;

fn main() {
    let output = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .expect("'git' MUST be installed");

    let mut commit_hash = String::from_utf8(output.stdout).expect("git hash MUST be valid UTF-8");
    assert_eq!(
        commit_hash.trim_end().len(),
        40,
        "git commit hash MUST be 40 characters long"
    );
    commit_hash.truncate(9);

    println!("cargo:rustc-env=COMMIT_HASH={}", commit_hash);
    println!("cargo::rustc-check-cfg=cfg(tracing_unstable)");
}
