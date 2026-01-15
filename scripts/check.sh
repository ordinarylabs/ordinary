#!/bin/sh

set -e
set -x

# preflight checks
cargo clippy --fix --allow-dirty
cargo fmt