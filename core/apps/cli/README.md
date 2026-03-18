<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

# Ordinary CLI

[![crates.io](https://img.shields.io/crates/v/ordinary.svg)](https://crates.io/crates/ordinary/0.6.0-pre.7)
[![docs.rs](https://img.shields.io/docsrs/ordinary/0.6.0-pre.7)](https://docs.rs/ordinary/0.6.0-pre.7)
[![dependency status](https://deps.rs/crate/ordinary/0.6.0-pre.7/status.svg)](https://deps.rs/crate/ordinary/0.6.0-pre.7)
[![License: AGPL v3](https://img.shields.io/badge/License-AGPL_v3-blue.svg)](https://www.gnu.org/licenses/agpl-3.0)

Command line tools for Ordinary.

The Ordinary CLI is built with [Clap](https://docs.rs/clap/latest/clap/).

## Installation

```sh
## wasm components
rustup target add wasm32-wasip1 wasm32-unknown-unknown

## ordinary executables
cargo install ordinary@0.6.0-pre.7
cargo install ordinaryd@0.6.0-pre.7
```

Optionally [install](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/scripts/install/binaryen) Binaryen
`wasm-opt`.

## Quick Start

Create and build new project `example.com`.

```sh
ordinary new . example.com && ordinary build example.com
```

Run new project at <http://localhost:8080>.

```sh
ordinaryd app --project-dir example.com --port 8080 --insecure
```

## CLI Documentation

```sh
ordinary --help
```

See: [docs/cli-reference.md](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/core/apps/cli/docs/cli-reference.md).

## License

Copyright 2026 Ordinary Labs, LLC

Licensed under the GNU `AGPLv3`: <https://www.gnu.org/licenses/agpl-3.0.html>

## Security

THIS CODE HAS NOT BEEN AUDITED OR REVIEWED. USE AT YOUR OWN RISK.

Refer to the [Security Policy](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/SECURITY.md).
