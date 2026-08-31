<!--
Copyright (C) 2026 The Ordinary Authors.

SPDX-License-Identifier: BSD-3-Clause
-->

# Quick Start

## Install CLI

Prebuilt releases are provided [here](https://codeberg.org/ordinarylabs/Ordinary/releases).

**Note:** When building from source, [`esbuild`](https://esbuild.github.io/getting-started/#install-esbuild)
will need to be installed because it is used to bundle the
[built-in](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/core/servers/app/assets/v1)
TypeScript/JavaScript files.

### git

```sh
## clone
git clone https://codeberg.org/ordinarylabs/Ordinary.git

## install
cargo install --path Ordinary/crates/apps/cli/
```

### crates.io

```sh
## install with RUSTFLAGS="--cfg tracing_unstable" to get nested JSON in logs
cargo install ordinary@0.11.0

## OR if your platform has prebuilt binaries in <https://codeberg.org/ordinarylabs/Ordinary/releases>
cargo binstall ordinary@0.11.0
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

## Install Components

**IMPORTANT:** If you do not already have Rust installed, you will need to run `ordinary doctor --fix rust` or install
it [here](https://rust-lang.org/tools/install/); you will also need to install the WebAssembly tooling in order to build your templates and actions:

```sh
ordinary doctor --fix wasm,exiftool -v
```

## Create an App

```sh
ordinary app new you.ordinary.host -v
cd you.ordinary.host
```

## Build the App

```sh
ordinary app build -vf
```

## Run the App Locally

```sh
ordinary app start
```
