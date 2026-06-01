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
cp ./target/release/ordinary ./release/ordinary-"$platform"
openssl dgst -sha256 -out ./release/ordinary-"$platform".sha256 ./release/ordinary-"$platform"

cp ./target/x86_64-unknown-linux-gnu/release/ordinary ./release/ordinary-x86_64-unknown-linux-gnu
openssl dgst -sha256 -out ./release/ordinary-x86_64-unknown-linux-gnu.sha256 ./release/ordinary-x86_64-unknown-linux-gnu

cp ./target/aarch64-unknown-linux-gnu/release/ordinary ./release/ordinary-aarch64-unknown-linux-gnu
openssl dgst -sha256 -out ./release/ordinary-aarch64-unknown-linux-gnu.sha256 ./release/ordinary-aarch64-unknown-linux-gnu

cp ./target/x86_64-unknown-linux-musl/release/ordinary ./release/ordinary-x86_64-unknown-linux-musl
openssl dgst -sha256 -out ./release/ordinary-x86_64-unknown-linux-musl.sha256 ./release/ordinary-x86_64-unknown-linux-musl

cp ./target/aarch64-unknown-linux-musl/release/ordinary ./release/ordinary-aarch64-unknown-linux-musl
openssl dgst -sha256 -out ./release/ordinary-aarch64-unknown-linux-musl.sha256 ./release/ordinary-aarch64-unknown-linux-musl

# ordinaryd (daemon)
cp ./target/release/ordinaryd ./release/ordinaryd-"$platform"
openssl dgst -sha256 -out ./release/ordinaryd-"$platform".sha256 ./release/ordinaryd-"$platform"

cp ./target/x86_64-unknown-linux-gnu/release/ordinaryd ./release/ordinaryd-x86_64-unknown-linux-gnu
openssl dgst -sha256 -out ./release/ordinaryd-x86_64-unknown-linux-gnu.sha256 ./release/ordinaryd-x86_64-unknown-linux-gnu

cp ./target/aarch64-unknown-linux-gnu/release/ordinaryd ./release/ordinaryd-aarch64-unknown-linux-gnu
openssl dgst -sha256 -out ./release/ordinaryd-aarch64-unknown-linux-gnu.sha256 ./release/ordinaryd-aarch64-unknown-linux-gnu

cp ./target/x86_64-unknown-linux-musl/release/ordinaryd ./release/ordinaryd-x86_64-unknown-linux-musl
openssl dgst -sha256 -out ./release/ordinaryd-x86_64-unknown-linux-musl.sha256 ./release/ordinaryd-x86_64-unknown-linux-musl

cp ./target/aarch64-unknown-linux-musl/release/ordinaryd ./release/ordinaryd-aarch64-unknown-linux-musl
openssl dgst -sha256 -out ./release/ordinaryd-aarch64-unknown-linux-musl.sha256 ./release/ordinaryd-aarch64-unknown-linux-musl