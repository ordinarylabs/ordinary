// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

fn main() {
    println!("cargo::rustc-check-cfg=cfg(tracing_unstable)");
}
