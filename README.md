<!--
Copyright (C) 2026 The Ordinary Authors.

SPDX-License-Identifier: BSD-3-Clause
-->

![ORDINARY](./header.svg)

---

[![crates.io](https://img.shields.io/crates/v/ordinary.svg)](https://crates.io/crates/ordinary/0.11.0)
[![docs.rs](https://img.shields.io/docsrs/ordinary/0.11.0)](https://docs.rs/ordinary/0.11.0)
[![dependency status](https://deps.rs/crate/ordinary/0.11.0/status.svg)](https://deps.rs/crate/ordinary/0.11.0)
[![License: BSD-3-Clause](https://img.shields.io/badge/license-BSD--3--Clause-blue
)](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/LICENSE)

A web server, CMS, proxy, cache, auth provider, database, edge runtime, and observability platform, all rolled into one.

### Details

- Storage built atop [LMDB](https://docs.rs/saferlmdb/latest/saferlmdb/) ⚡️
- Host and App servers written in [Rust](https://rust-lang.org) 🦀
- Function execution sandboxed using [wasmtime](https://docs.rs/wasmtime/latest/wasmtime/) 🕸️
- Authentication extends the [OPAQUE](https://docs.rs/opaque-ke/latest/opaque_ke/) protocol 🔐

## Structure

```
| Host 🛠️ (api.example.com)
    | auth 🔒
    | monitor 📊
    | App(s) 🌐 (you.example.com)
        | templates 📄
        | storage 💾
            | assets 🖼️
            | content 🔤
            | cache ⏳
            | models 🗄️
            | secrets 🔑
        | auth 🔒
        | actions 🎬
        | integrations 🔗
        
| App Clients 📱
    | templates 📄
    | assets 🖼️
    | events 🪵
    | flags 🚩
    | auth 🔒
    | actions 🎬
```

## Features

- Automatic TLS with Let's Encrypt
- Strict Content Security Policy with reports on by default
- Route-level CSP, CORS, timeout and caching configuration
- Client-signed tokens for all API interaction
- Time-based one-time passcode MFA
- Single or multi-tenant daemon configuration
- Support for CNAMEs with built-in DNS record validation
- Multi-language support for Ordinary Functions (Rust, Go, JavaScript/TypeScript)
- Pre-compressed, server-side, persisted caching
- Client-side events using the beacon API

## Documentation

- CLI: [`ordinary`](crates/apps/cli/docs/cli-reference.md)
- Host & Application Servers: [`ordinaryd`](crates/apps/daemon/docs/cli-reference.md)
- App Configuration: [`ordinary.json`](crates/shared/config/docs/app-config-reference.md)
- Multi-tenant Host Configuration: [`ordinaryd.json`](crates/shared/config/docs/api-config-reference.md)
- Quick Start: [`quick-start.md`](docs/quick-start.md)

## Getting Started

### Install

- [Rust](https://rust-lang.org/tools/install/)
- [CLI](crates/apps/cli/README.md#installation)
- [daemon](crates/apps/daemon/README.md#installation)

### Build

```sh
ordinary app build -p examples/basic -v
```

### Run

```sh
ordinary app start -p examples/basic
```

View at <http://localhost:8080>.

### Help

Run the help command to see what other flags can be set.

```sh
ordinary app start --help
```

## Using Containers

### Build

```sh
docker app build -t ordinaryd .
```

### Run

(after `ordinary app build -p examples/basic`).

```sh
docker run -p 8080:80 -v ./examples/basic:/ordinaryd/project:ro ordinaryd
```

## Build From Source

In order to build from source you'll need to have `rust`/`cargo` and `esbuild` installed.

```sh
## clone
git clone https://codeberg.org/ordinarylabs/Ordinary.git

## install CLI
cargo install --path Ordinary/crates/apps/cli/

## install daemon (can take a bit)
cargo install --path Ordinary/crates/apps/daemon/ 
```

## 'AI' Usage

The authors of this project do not use 'AI', "agents", LLMs, or generative models
of any kind, and are not interested in contributions produced by anything other than
real, human, people.

## Social

- Mastodon: <a rel="me" href="https://ordinary.so/@ordinary">@ordinary</a>

## License

Copyright 2026 The Ordinary Authors

Licensed under the [`BSD-3-Clause`](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/LICENSE)

## Security

THIS CODE HAS NOT BEEN AUDITED OR REVIEWED. USE AT YOUR OWN RISK.

Refer to the [Security Policy](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/SECURITY.md).