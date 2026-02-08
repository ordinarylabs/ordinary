#!/bin/sh

set -e
set -x

# generate docs
cargo run -p ordinary --features docs
cargo run -p ordinaryd --features docs

# publish
cargo publish -p ordinary-types --allow-dirty --no-verify
cargo publish -p ordinary-config --allow-dirty --no-verify

cargo publish -p ordinary-obfuscation --allow-dirty --no-verify
cargo publish -p ordinary-build --allow-dirty --no-verify
cargo publish -p ordinary-modify --allow-dirty --no-verify
cargo publish -p ordinary-download --allow-dirty --no-verify

cargo publish -p ordinary-utils --allow-dirty --no-verify
cargo publish -p ordinary-monitor --allow-dirty --no-verify

cargo publish -p ordinary-auth --allow-dirty --no-verify
cargo publish -p ordinary-storage --allow-dirty --no-verify
cargo publish -p ordinary-integration --allow-dirty --no-verify
cargo publish -p ordinary-action --allow-dirty --no-verify
cargo publish -p ordinary-template --allow-dirty --no-verify

cargo publish -p ordinary-app --allow-dirty --no-verify
cargo publish -p ordinary-api --allow-dirty --no-verify

cargo publish -p ordinaryd --allow-dirty --no-verify
cargo publish -p ordinary --allow-dirty --no-verify

cargo publish -p ordinary-studio --allow-dirty --no-verify
