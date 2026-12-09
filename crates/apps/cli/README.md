<!--
Copyright (C) 2026 The Ordinary Authors.

SPDX-License-Identifier: BSD-3-Clause
-->

# Ordinary CLI

[![crates.io](https://img.shields.io/crates/v/ordinary.svg)](https://crates.io/crates/ordinary/0.13.0)
[![docs.rs](https://img.shields.io/docsrs/ordinary/0.13.0)](https://docs.rs/ordinary/0.13.0)
[![dependency status](https://deps.rs/crate/ordinary/0.13.0/status.svg)](https://deps.rs/crate/ordinary/0.13.0)
[![License: BSD-3-Clause](https://img.shields.io/badge/license-BSD--3--Clause-blue
)](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/LICENSE)

Command line interface for Ordinary.

<a href="https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/CONTRIBUTING.md#ai-policy"><img alt="made by hand" src="https://codeberg.org/ordinarylabs/Ordinary/raw/branch/main/made-by-hand.svg" height="120px" /></a>

## Installation

Prebuilt releases are provided [here](https://codeberg.org/ordinarylabs/Ordinary/releases).

**Note:** When building from source, [`esbuild`](https://esbuild.github.io/getting-started/#install-esbuild) 
will need to be installed because it is used to bundle the 
[built-in](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/core/servers/app/assets/v1)
TypeScript/JavaScript files.

### git

```sh
cargo install ordinary --git https://codeberg.org/ordinarylabs/Ordinary.git 
```

### crates.io

```sh
## ordinary CLI
cargo install ordinary@0.13.0

## OR if your platform has prebuilt binaries in <https://codeberg.org/ordinarylabs/Ordinary/releases>
cargo binstall ordinary@0.13.0
```

### Homebrew

```sh
## add the ordinarylabs tap
brew tap ordinarylabs/tap --custom-remote https://codeberg.org/ordinarylabs/homebrew-tap

## trust the ordinarylabs tap
brew trust ordinarylabs/tap

## supported for `aarch64-apple-darwin`, `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-gnu`
brew install ordinary
```

## Setup

```sh
## install system components
ordinary doctor --fix wasm,exiftool
```

## Quick Start

Create and build new project `example.com`.

```sh
ordinary app new example.com 
ordinary app build -p example.com
```

Run new project at <http://localhost:8443>.

```sh
ordinary app start -p example.com --insecure --stdio-logs
```

## CLI Documentation

```sh
ordinary --help
```

See: [docs/cli-reference.md](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/core/apps/cli/docs/cli-reference.md).

## CLI Completions

Add this line to your `.zshrc`, `.bashrc`, etc. to gain support for dynamic tab completions. 

```sh
## ~/.bashrc
eval "$(COMPLETE='bash' ordinary)"

## ~/.zshrc
eval "$(COMPLETE='zsh' ordinary)"
```

See: [clap_complete](https://docs.rs/clap_complete/latest/clap_complete/env/index.html).

## License

Copyright 2026 The Ordinary Authors

Licensed under [`BSD-3-Clause`](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/LICENSE)

## Security

THIS CODE HAS NOT BEEN AUDITED OR REVIEWED. USE AT YOUR OWN RISK.

Refer to the [SECURITY.md](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/SECURITY.md).
