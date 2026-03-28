<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

# Quick Start

## Install CLIs

```sh
cargo install ordinary@0.6.0-pre.9
cargo install ordinaryd@0.6.0-pre.9
```

## Install Components

```sh
ordinary doctor --fix wasm,wasm-opt -v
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
ordinaryd app --port 8080 --insecure --stdio-logs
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
