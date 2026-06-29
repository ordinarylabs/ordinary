<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

![ORDINARY](./header.svg)

---

[![crates.io](https://img.shields.io/crates/v/ordinary.svg)](https://crates.io/crates/ordinary/0.10.0)
[![docs.rs](https://img.shields.io/docsrs/ordinary/0.10.0)](https://docs.rs/ordinary/0.10.0)
[![dependency status](https://deps.rs/crate/ordinary/0.10.0/status.svg)](https://deps.rs/crate/ordinary/0.10.0)
[![License: AGPL v3](https://img.shields.io/badge/License-AGPL_v3-blue.svg)](https://www.gnu.org/licenses/agpl-3.0)

A web server, CMS, proxy, cache, auth provider, database, edge runtime, and observability platform, all rolled into one.

### Details

- Storage built atop [LMDB](https://docs.rs/saferlmdb/latest/saferlmdb/) ⚡️
- API and App servers written in [Rust](https://rust-lang.org) 🦀
- Guest code execution sandboxed using [wasmtime](https://docs.rs/wasmtime/latest/wasmtime/) 🕸️
- Cross-platform Studio UI implemented with [Tauri](https://tauri.app) & [Svelte](https://svelte.dev) 💻
- Authentication extends the [OPAQUE](https://docs.rs/opaque-ke/latest/opaque_ke/) protocol 🔐
- Efficient log indexing/querying via [tantivy](https://docs.rs/tantivy/latest/tantivy/) 🐎

## Structure

```
| API 🛠️ (api.example.com)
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
- Templates escape runtime string values by default
- Actions and Templates can only access host fns allocated by the App Server
- Client-signed tokens for all API interaction
- Time-based one-time passcode MFA
- Single or multi-tenant daemon configuration
- Support for CNAMEs with built-in DNS record validation
- Templates compiled and validated at build time
- Rust and JavaScript language support for Actions (more to come)
- HTTP and pre-compressed, server-side persisted caching
- Client-side events using the beacon API

## Documentation

- CLI: [`ordinary`](core/apps/cli/docs/cli-reference.md)
- API & Application Servers: [`ordinaryd`](core/apps/daemon/docs/cli-reference.md)
- App Configuration: [`ordinary.json`](core/shared/config/docs/app-config-reference.md)
- Multi-tenant API Configuration: [`ordinaryd.json`](core/shared/config/docs/api-config-reference.md)
- Quick Start: [`quick-start.md`](docs/quick-start.md)

## Getting Started

### Install

- [Rust](https://rust-lang.org/tools/install/)
- [CLI](core/apps/cli/README.md#installation)
- [daemon](core/apps/daemon/README.md#installation)

### Build

```sh
ordinary build -p examples/basic -v
```

### Run

```sh
ordinary start -p examples/basic
```

View at <http://localhost:8080>.

### Help

Run the help command to see what other flags can be set.

```sh
ordinary start --help
```

## Using Containers

### Build

```sh
docker build -t ordinaryd .
```

### Run

(after `ordinary build -p examples/basic`).

```sh
docker run -p 8080:80 -v ./examples/basic:/ordinaryd/project:ro ordinaryd
```

## Build From Source

In order to build from source you'll need to have `rust`/`cargo` and `esbuild` installed.

```sh
## clone
git clone https://codeberg.org/ordinarylabs/Ordinary.git

## install CLI
cargo install --path Ordinary/core/apps/cli/ --debug 
## `--debug` is optional but will make installation much faster
## and won't meaningfully impact local development performance

## install daemon (can take a bit)
cargo install --path Ordinary/core/apps/daemon/ 
```

## 'AI' Usage

The authors of this project do not use 'AI', "agents", LLMs, or generative models
of any kind, and are not interested in contributions produced by anything other than
real, human, people.

## Social

- Mastodon: <a rel="me" href="https://ordinary.so/@ordinary">@ordinary</a>

## License

Copyright 2026 Ordinary Labs, LLC

Licensed under the GNU `AGPLv3`: <https://www.gnu.org/licenses/agpl-3.0.html>

## Security

THIS CODE HAS NOT BEEN AUDITED OR REVIEWED. USE AT YOUR OWN RISK.

Refer to the [Security Policy](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/SECURITY.md).