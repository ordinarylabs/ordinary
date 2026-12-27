#!/bin/sh

# Copyright (C) 2026 The Ordinary Authors.
#
# SPDX-License-Identifier: BSD-3-Clause

# install cross
cargo install cross --git https://github.com/cross-rs/cross

rustup toolchain uninstall stable-x86_64-unknown-linux-gnu
rustup toolchain install stable-x86_64-unknown-linux-gnu --force-non-host

## manually pull docker components
docker pull --platform linux/amd64 ghcr.io/cross-rs/x86_64-unknown-netbsd:main

docker pull --platform linux/amd64 ghcr.io/cross-rs/aarch64-unknown-freebsd:main
docker pull --platform linux/amd64 ghcr.io/cross-rs/x86_64-unknown-freebsd:main

docker pull --platform linux/amd64 ghcr.io/cross-rs/aarch64-unknown-linux-gnu:main
docker pull --platform linux/amd64 ghcr.io/cross-rs/x86_64-unknown-linux-gnu:main

docker pull --platform linux/amd64 ghcr.io/cross-rs/aarch64-unknown-linux-musl:main
docker pull --platform linux/amd64 ghcr.io/cross-rs/x86_64-unknown-linux-musl:main
