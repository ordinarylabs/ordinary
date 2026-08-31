#!/bin/sh

# Copyright (C) 2026 The Ordinary Authors.
#
# SPDX-License-Identifier: BSD-3-Clause

set -e
set -x

# check licenses
cargo deny check licenses

# lint and format
cargo clippy --fix --allow-dirty
cargo fmt