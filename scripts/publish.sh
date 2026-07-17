#!/bin/sh

# Copyright (C) 2026 Ordinary Labs, LLC.
#
# SPDX-License-Identifier: AGPL-3.0-only

set -e
set -x

# generate docs
#cargo run -p ordinary --features docs
#cargo run -p ordinaryd --features docs
#cargo run -p ordinary-config --features docs
#cargo run -p ordinary-template --features docs

# add licence and copyright header to files
#reuse annotate \
#    --copyright="Ordinary Labs, LLC." \
#    --copyright-prefix string-c \
#    --merge-copyrights \
#    --license="AGPL-3.0-only" \
#    (core|sdks|.cargo|scripts|examples)/**/*(.rs|.toml|.svelte|.js|.ts|.sh|.md|.html|.css) README.md Cargo.toml Dockerfile

# publish
cargo publish -p ordinary-test-utils --allow-dirty --no-verify
cargo publish -p ordinary-build-utils --allow-dirty --no-verify

cargo publish -p ordinary-types --allow-dirty
cargo publish -p ordinary-config --allow-dirty

cargo publish -p ordinary-obfuscation --allow-dirty --no-verify
cargo publish -p ordinary-build --allow-dirty --no-verify
cargo publish -p ordinary-modify --allow-dirty --no-verify
cargo publish -p ordinary-download --allow-dirty --no-verify
cargo publish -p ordinary-doctor --allow-dirty --no-verify
cargo publish -p ordinary-builtins --allow-dirty

cargo publish -p ordinary-monitor --allow-dirty --no-verify
cargo publish -p ordinary-utils --allow-dirty

cargo publish -p ordinary-middleware --allow-dirty --no-verify
cargo publish -p ordinary-auth --allow-dirty --no-verify
cargo publish -p ordinary-storage --allow-dirty --no-verify
cargo publish -p ordinary-integration --allow-dirty --no-verify
cargo publish -p ordinary-action --allow-dirty --no-verify
cargo publish -p ordinary-template --allow-dirty --no-verify
cargo publish -p ordinary-assets --allow-dirty --no-verify
cargo publish -p ordinary-proxy --allow-dirty --no-verify

cargo publish -p ordinary-app --allow-dirty --no-verify
cargo publish -p ordinary-api --allow-dirty --no-verify

cargo publish -p ordinaryd --allow-dirty --no-verify
cargo publish -p ordinary --allow-dirty --no-verify

cargo publish -p ordinary-studio --allow-dirty --no-verify
