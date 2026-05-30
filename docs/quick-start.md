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
cargo install ordinary@0.6.0-pre.14
```

## Install Components

```sh
ordinary doctor --fix wasm,wasm-opt,exiftool -v
```

## Create an App

```sh
ordinary new your.example.com -v
cd your.example.com
```

## Build the App

```sh
ordinary build -i -v
```

## Run the App Locally

```sh
ordinary start --stdio-logs --insecure
```

## Register with API Server

```sh
ordinary accounts register api.example.com example --password 'secure.password' --invite 'B64_ENCODED_TOKEN' -v
```

Use the QR code to store the TOTP MFA code. Store the recovery codes in a password manager.

## Login to the API Server

```sh
ordinary accounts login api.example.com example --password 'secure.password' --mfa 123456 -v
```

## Deploy App's `ordinary.json`

```sh
ordinary deploy -v
```

## Publish App content, assets and templates to the API Server

```sh
ordinary publish -v
```

## Patch App's `ordinary.json` to API Server When Changes are Made

```sh
ordinary patch -v
```
