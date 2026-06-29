<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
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
cargo install --path Ordinary/core/apps/cli/ --debug 
## `--debug` is optional but will make installation much faster
## and won't meaningfully impact local development performance
```

### crates.io

```sh
## ordinary CLI
cargo install ordinary@0.10.0

## OR if your platform has prebuilt binaries in <https://codeberg.org/ordinarylabs/Ordinary/releases>
cargo binstall ordinary@0.10.0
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
ordinary doctor --fix wasm,wasm-opt,exiftool -v
```

## Create an App

```sh
ordinary new you.ordinary.host -v
cd you.ordinary.host
```

## Build the App

```sh
ordinary build -i -v
```

## Run the App Locally

```sh
ordinary start
```

## Register with API Server

This portion requires you to get an invite token from <https://ordinary.host>, or you can set up
your own API server by installing and running [`ordinaryd`](../core/apps/daemon/README.md#installation).

**NOTE:** if you're not quite ready to deploy but want to see what else is possible, take a look in
the [`examples/`](../examples) directory.

```sh
ordinary accounts register https://api.ordinary.host you --password 'secure.password' --invite 'B64_ENCODED_TOKEN' -v
```

Use the QR code to store the TOTP MFA code. Store the recovery codes in a password manager.

## Login to the API Server

```sh
ordinary accounts login https://api.ordinary.host you --password 'secure.password' --mfa 123456 -v
```

## Publish App

Deploys `ordinary.json`, updates content, writes assets and uploads templates to the API Server.

```sh
ordinary publish -v
```
