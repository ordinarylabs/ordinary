<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

<h1 style="color:transparent;height:0;margin:0;padding:0">Ordinary</h1>

![ORDINARY](./header.svg)

---

[![crates.io](https://img.shields.io/crates/v/ordinary.svg)](https://crates.io/crates/ordinary)
[![docs.rs](https://img.shields.io/docsrs/ordinary/0.6.0-pre.2)](https://docs.rs/ordinary/0.6.0-pre.2)
[![dependency status](https://deps.rs/crate/ordinary/0.6.0-pre.2/status.svg)](https://deps.rs/crate/ordinary/0.6.0-pre.2)
[![License: AGPL v3](https://img.shields.io/badge/License-AGPL_v3-blue.svg)](https://www.gnu.org/licenses/agpl-3.0)

A web server, CMS, asset manager, proxy, content cache, auth provider,
relational database, ORM, edge runtime, and observability platform, all rolled into one.

*(or at least that's the goal...)*

### Details

- API and App servers written in [Rust](https://rust-lang.org) 🦀
- Authentication extends the [OPAQUE](https://docs.rs/opaque-ke/latest/opaque_ke/) protocol 🔐
- Monitoring leverages [tantivy](https://docs.rs/tantivy/latest/tantivy/) for logline indexing/querying 🐎
- Templates and Actions sandboxed with [wasmtime](https://docs.rs/wasmtime/latest/wasmtime/) 🕸️
- Storage components built on [LMDB](https://docs.rs/saferlmdb/latest/saferlmdb/) ⚡️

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

## Getting Started

### Install

Rust and WebAssembly components.

```sh
## rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

```sh
## wasm components
rustup target add wasm32-wasip1 wasm32-unknown-unknown
```

`ordinary` CLI and `ordinaryd` server.

```sh
## ordinary CLI
cargo install ordinary@0.6.0-pre.2

## ordinary daemon
cargo install ordinaryd@0.6.0-pre.2
```

Optionally [install](./scripts/install/binaryen) Binaryen `wasm-opt`.

### Build

```sh
ordinary build -p ./examples/static -vv
```

### Run

```sh
ordinaryd app --project-dir ./examples/static --port 8080 --insecure
```

View at <http://localhost:8080>.

### Help

Run the help command to see what other flags can be set (e.g. `--stdio-logs`).

```sh
ordinaryd app --help
```

## Using Containers

### Build

```sh
docker build -t ordinaryd .
```

### Run

(after `ordinary build -p ./examples/static`).

```sh
docker run -p 8080:80 -v ./examples/static:/ordinaryd/project:ro ordinaryd
```

## Documentation

- [`ordinary`](core/apps/cli/docs/cli-reference.md)
- [`ordinaryd`](core/apps/daemon/docs/cli-reference.md)

# Features

- Automatic TLS with Let's Encrypt
- Strict Content Security Policy with reports on by default
- Route-level CSP, CORS, timeout and caching configuration
- Templates escape runtime string values by default
- Actions and Templates can only access host fns allocated by the App Server
- Doubly-signed tokens for all API interaction
- Time-based one-time passcode MFA
- Single or multi-tenant daemon configuration
- Support for CNAMEs with built-in DNS record validation
- Templates compiled and validated at build time
- Rust and JavaScript language support for Actions (more to come)
- HTTP and pre-compressed, server-side persisted caching
- Client-side events using the beacon API

## 'AI' Contributions

The authors of this project do not use 'AI', "agents", LLMs, or generative models
of any kind, and are not interested in contributions produced by anything other than
real, human, people.

## License

Copyright 2026 Ordinary Labs, LLC

Licensed under the GNU `AGPLv3`: <https://www.gnu.org/licenses/agpl-3.0.html>