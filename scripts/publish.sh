#!/bin/sh

# Copyright (C) 2026 The Ordinary Authors.
#
# SPDX-License-Identifier: BSD-3-Clause

set -e
set -x

# generate docs
cargo run -p ordinary --features docs
cargo run -p ordinaryd --features docs
cargo run -p ordinary-config --features docs
cargo run -p ordinary-function --features docs
# swap $HOME/.ordinary for ~/.ordinary for "Default: " in docs
find . -name '*.md' -exec sed -i '' -e "s|$HOME/.ordinary|~/.ordinary|g" {} \;

# add licence and copyright header to files
#reuse annotate \
#    --copyright="Ordinary Labs, LLC." \
#    --copyright-prefix string-c \
#    --merge-copyrights \
#    --license="BSD-3-Clause" \
#    (core|sdks|.cargo|scripts|examples)/**/*(.rs|.toml|.svelte|.js|.ts|.sh|.md|.html|.css) README.md Cargo.toml Dockerfile

# publish
cargo publish -p ordinary-test-utils --allow-dirty
cargo publish -p ordinary-build-utils --allow-dirty

cargo publish -p ordinary-types --allow-dirty
cargo publish -p ordinary-config --allow-dirty

cargo publish -p ordinary-doctor --allow-dirty --no-verify
cargo publish -p ordinary-builtins --allow-dirty

cargo publish -p ordinary-auth --allow-dirty --no-verify
cargo publish -p ordinary-storage --allow-dirty --no-verify
cargo publish -p ordinary-monitor --allow-dirty --no-verify

cargo publish -p ordinary-server-utils --allow-dirty

cargo publish -p ordinary-function --allow-dirty --no-verify
cargo publish -p ordinary-template --allow-dirty

cargo publish -p ordinary-build --allow-dirty
cargo publish -p ordinary-modify --allow-dirty

cargo publish -p ordinary-app --allow-dirty --no-verify
cargo publish -p ordinary-api --allow-dirty --no-verify

cargo publish -p ordinaryd --allow-dirty --no-verify
cargo publish -p ordinary --allow-dirty --no-verify
