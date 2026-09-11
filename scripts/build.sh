#!/bin/sh

# Copyright (C) 2026 The Ordinary Authors.
#
# SPDX-License-Identifier: BSD-3-Clause

set -e
set -x

# build artifacts

cargo build --release -p ordinary
cargo build --release -p ordinaryd

# ensure cross is installed properly
# will print a message and exit quickly if already installed
cargo install cross --git https://github.com/cross-rs/cross

export CROSS_BUILD_ENV_PASSTHROUGH="ORDINARY_BUILD_SKIP_WASM32_UNKNOWN_UNKNOWN=1"

# FreeBSD
cross build --release --target x86_64-unknown-freebsd -p ordinary
cross build --release --target x86_64-unknown-freebsd -p ordinaryd
cross build --release --target aarch64-unknown-freebsd -p ordinary
cross build --release --target aarch64-unknown-freebsd -p ordinaryd

# Linux GNU
cross build --release --target x86_64-unknown-linux-gnu -p ordinary
cross build --release --target x86_64-unknown-linux-gnu -p ordinaryd
cross build --release --target aarch64-unknown-linux-gnu -p ordinary
cross build --release --target aarch64-unknown-linux-gnu -p ordinaryd

# Linux MUSL
cross build --release --target x86_64-unknown-linux-musl -p ordinary
cross build --release --target x86_64-unknown-linux-musl -p ordinaryd
cross build --release --target aarch64-unknown-linux-musl -p ordinary
cross build --release --target aarch64-unknown-linux-musl -p ordinaryd

# copy artifacts to ./release

platform=$(rustc -vV | sed -n 's|host: ||p')

mkdir -p release

# ordinary (cli)
cp target/release/ordinary release/ordinary-"$platform"
zip -r release/ordinary-"$platform".zip release/ordinary-"$platform"
openssl dgst -sha256 -out release/ordinary-"$platform".zip.sha256 release/ordinary-"$platform".zip
rm release/ordinary-"$platform"

# ordinaryd (daemon)
cp target/release/ordinaryd release/ordinaryd-"$platform"
zip -r release/ordinaryd-"$platform".zip release/ordinaryd-"$platform"
openssl dgst -sha256 -out release/ordinaryd-"$platform".zip.sha256 release/ordinaryd-"$platform".zip
rm release/ordinaryd-"$platform"

# ordinary (cli)
for platform in x86_64-unknown-freebsd aarch64-unknown-freebsd x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu x86_64-unknown-linux-musl aarch64-unknown-linux-musl
do
  cp target/"$platform"/release/ordinary release/ordinary-"$platform"
  zip -r release/ordinary-"$platform".zip release/ordinary-"$platform"
  openssl dgst -sha256 -out release/ordinary-"$platform".zip.sha256 release/ordinary-"$platform".zip
  rm release/ordinary-"$platform"
done

# ordinaryd (daemon)
for platform in x86_64-unknown-freebsd aarch64-unknown-freebsd x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu x86_64-unknown-linux-musl aarch64-unknown-linux-musl
do
  cp target/"$platform"/release/ordinaryd release/ordinaryd-"$platform"
  zip -r release/ordinaryd-"$platform".zip release/ordinaryd-"$platform"
  openssl dgst -sha256 -out release/ordinaryd-"$platform".zip.sha256 release/ordinaryd-"$platform".zip
  rm release/ordinaryd-"$platform"
done
