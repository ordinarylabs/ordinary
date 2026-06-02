#!/bin/sh

# Copyright (C) 2026 Ordinary Labs, LLC.
#
# SPDX-License-Identifier: AGPL-3.0-only

set -e
set -x

# build artifacts
cargo build --release -p ordinary
cargo build --release -p ordinaryd

cross build --release --target x86_64-unknown-linux-gnu -p ordinary
cross build --release --target x86_64-unknown-linux-gnu -p ordinaryd
cross build --release --target aarch64-unknown-linux-gnu -p ordinary
cross build --release --target aarch64-unknown-linux-gnu -p ordinaryd

cross build --release --target x86_64-unknown-linux-musl -p ordinary
cross build --release --target x86_64-unknown-linux-musl -p ordinaryd
cross build --release --target aarch64-unknown-linux-musl -p ordinary
cross build --release --target aarch64-unknown-linux-musl -p ordinaryd

# copy artifacts to ./release
platform=$(rustc -vV | sed -n 's|host: ||p')

mkdir -p release

# ordinary (cli)
zip -r release/ordinary-"$platform".zip target/release/ordinary
openssl dgst -sha256 -out release/ordinary-"$platform".zip.sha256 release/ordinary-"$platform".zip

zip -r release/ordinary-x86_64-unknown-linux-gnu.zip target/x86_64-unknown-linux-gnu/release/ordinary
openssl dgst -sha256 -out release/ordinary-x86_64-unknown-linux-gnu.zip.sha256 release/ordinary-x86_64-unknown-linux-gnu.zip

zip -r release/ordinary-aarch64-unknown-linux-gnu.zip target/aarch64-unknown-linux-gnu/release/ordinary
openssl dgst -sha256 -out release/ordinary-aarch64-unknown-linux-gnu.zip.sha256 release/ordinary-aarch64-unknown-linux-gnu.zip

zip -r release/ordinary-x86_64-unknown-linux-musl.zip target/x86_64-unknown-linux-musl/release/ordinary
openssl dgst -sha256 -out release/ordinary-x86_64-unknown-linux-musl.zip.sha256 release/ordinary-x86_64-unknown-linux-musl.zip

zip -r release/ordinary-aarch64-unknown-linux-musl.zip target/aarch64-unknown-linux-musl/release/ordinary
openssl dgst -sha256 -out release/ordinary-aarch64-unknown-linux-musl.zip.sha256 release/ordinary-aarch64-unknown-linux-musl.zip

# ordinaryd (daemon)
zip -r release/ordinaryd-"$platform".zip target/release/ordinaryd
openssl dgst -sha256 -out release/ordinaryd-"$platform".zip.sha256 release/ordinaryd-"$platform".zip

zip -r release/ordinaryd-x86_64-unknown-linux-gnu.zip target/x86_64-unknown-linux-gnu/release/ordinaryd
openssl dgst -sha256 -out release/ordinaryd-x86_64-unknown-linux-gnu.zip.sha256 release/ordinaryd-x86_64-unknown-linux-gnu.zip

zip -r release/ordinaryd-aarch64-unknown-linux-gnu.zip target/aarch64-unknown-linux-gnu/release/ordinaryd
openssl dgst -sha256 -out release/ordinaryd-aarch64-unknown-linux-gnu.zip.sha256 release/ordinaryd-aarch64-unknown-linux-gnu.zip

zip -r release/ordinaryd-x86_64-unknown-linux-musl.zip target/x86_64-unknown-linux-musl/release/ordinaryd
openssl dgst -sha256 -out release/ordinaryd-x86_64-unknown-linux-musl.zip.sha256 release/ordinaryd-x86_64-unknown-linux-musl.zip

zip -r release/ordinaryd-aarch64-unknown-linux-musl.zip target/aarch64-unknown-linux-musl/release/ordinaryd
openssl dgst -sha256 -out release/ordinaryd-aarch64-unknown-linux-musl.zip.sha256 release/ordinaryd-aarch64-unknown-linux-musl.zip