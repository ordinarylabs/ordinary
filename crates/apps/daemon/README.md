<!--
Copyright (C) 2026 The Ordinary Authors.

SPDX-License-Identifier: BSD-3-Clause
-->

# Ordinary Server

[![crates.io](https://img.shields.io/crates/v/ordinaryd.svg)](https://crates.io/crates/ordinaryd/0.13.0)
[![docs.rs](https://img.shields.io/docsrs/ordinaryd/0.13.0)](https://docs.rs/ordinaryd/0.13.0)
[![dependency status](https://deps.rs/crate/ordinaryd/0.13.0/status.svg)](https://deps.rs/crate/ordinaryd/0.13.0)
[![License: BSD-3-Clause](https://img.shields.io/badge/license-BSD--3--Clause-blue
)](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/LICENSE)

Server daemon for Ordinary.

<a href="https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/CONTRIBUTING.md#ai-policy"><img alt="made by hand" src="https://codeberg.org/ordinarylabs/Ordinary/raw/branch/main/made-by-hand.svg" height="120px" /></a>

## Installation

Prebuilt releases are provided [here](https://codeberg.org/ordinarylabs/Ordinary/releases).

**Note:** When building from source, [`esbuild`](https://esbuild.github.io/getting-started/#install-esbuild)
will need to be installed because it is used to bundle the
[built-in](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/core/servers/app/assets/v1)
TypeScript/JavaScript files.

### git

```sh
cargo install ordinaryd --git https://codeberg.org/ordinarylabs/Ordinary.git 
```

### crates.io

```sh
## install with RUSTFLAGS="--cfg tracing_unstable" to get nested JSON in logs
cargo install ordinaryd@0.13.0

## OR if your platform has prebuilt binaries in <https://codeberg.org/ordinarylabs/Ordinary/releases>
cargo binstall ordinaryd@0.13.0
```

### Homebrew

```sh
## add the ordinarylabs tap
brew tap ordinarylabs/tap --custom-remote https://codeberg.org/ordinarylabs/homebrew-tap

## trust the ordinarylabs tap
brew trust ordinarylabs/tap

## supported for `aarch64-apple-darwin`, `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-gnu`
brew install ordinaryd
```

## Quick Start

Initialize a new instance.

```sh
ordinaryd init host.example.com --password '******'
```

Start initialized instance.

```sh
ordinaryd host --insecure --swagger
```

## CLI Documentation

```sh
ordinaryd --help
```

See: [docs/cli-reference.md](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/core/apps/daemon/docs/cli-reference.md).

## On Shutdown (terminate/ctrl-c)

When shutdown, the daemon should "gracefully" shut down all open http1/http2 connections
via [`hyper`'s](https://docs.rs/hyper/latest/hyper/) [`graceful_shutdown`](https://docs.rs/hyper-util/latest/hyper_util/server/conn/auto/struct.UpgradeableConnection.html#method.graceful_shutdown) method; this should allow for all connection dependent 
tasks to resolve prior to termination.

### Known Issue/Bug

Cancellation of async tasks sometimes takes minutes or never fully cancels.
If this happens to you, it can be better to just `kill` the process.

## License

Copyright 2026 The Ordinary Authors

Licensed under [`BSD-3-Clause`](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/LICENSE)

## Security

THIS CODE HAS NOT BEEN AUDITED OR REVIEWED. USE AT YOUR OWN RISK.

Refer to the [SECURITY.md](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/SECURITY.md).
