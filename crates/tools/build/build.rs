// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

fn main() {
    println!("cargo::rustc-check-cfg=cfg(tracing_unstable)");
}
