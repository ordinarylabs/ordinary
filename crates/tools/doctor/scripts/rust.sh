#!/bin/sh

# Copyright (C) 2026 The Ordinary Authors.
#
# SPDX-License-Identifier: BSD-3-Clause

set -e
set -x

curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
