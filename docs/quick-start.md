<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

# Quick Start

## Install CLIs

```sh
cargo install ordinary@0.6.0-pre.8
cargo install ordinaryd@0.6.0-pre.8
```

## Install Components

```sh
ordinary doctor --fix wasm wasm-opt -vvv
```

## Create an App

```sh
ordinary new . example.orindary.host
cd example.ordinary.host
```

## Build the App

```sh
ordinary build -i -vvv
```

## Run the App Locally

```sh
ordinaryd app --port 8080 --insecure --stdio-logs
```

## Register with API Server

```sh
ordinary accounts register api.ordinary.host example --password 'secure.password' --invite 'B64_ENCODED_TOKEN' -vvv
```

Use the QR code to store the TOTP MFA code. Store the recovery codes in a password manager.

## Login to the API Server

```sh
ordinary accounts login api.ordinary.host example --password 'secure.password' --mfa 123456 -vvv
```

## Publish the App to the API Server

```sh
ordinary publish -vvv
```
