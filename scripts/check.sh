#!/bin/sh

# Copyright (C) 2026 Ordinary Labs, LLC.
#
# SPDX-License-Identifier: AGPL-3.0-only

set -e
set -x

# check licenses
cargo deny check licenses

# lint and format
cargo clippy --fix --allow-dirty
cargo fmt