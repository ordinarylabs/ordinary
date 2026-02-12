# Ordinary

[![crates.io](https://img.shields.io/crates/v/ordinary.svg)](https://crates.io/crates/ordinary)
[![docs.rs](https://docs.rs/ordinary/badge.svg)](https://docs.rs/ordinary/)
[![dependency status](https://deps.rs/crate/ordinary/0.6.0-pre.0/status.svg)](https://deps.rs/crate/ordinary/0.6.0-pre.0)
[![License: AGPL v3](https://img.shields.io/badge/License-AGPL_v3-blue.svg)](https://www.gnu.org/licenses/agpl-3.0)

A web server, CMS, asset manager, proxy, content cache, auth provider,
relational database, ORM, edge runtime, and observability platform, all rolled into one.

*(or at least that's the goal...)*

### Details

- API and App servers written in Rust 🦀
- Authentication extends the [OPAQUE](https://docs.rs/opaque-ke/latest/opaque_ke/) protocol 🔐
- Monitoring leverages [tantivy](https://docs.rs/tantivy/latest/tantivy/) for logline indexing/querying 🐎
- Templates and Actions sandboxed with [wasmtime](https://docs.rs/wasmtime/latest/wasmtime/) 🕸️
- Storage components built on [LMDB](https://docs.rs/saferlmdb/0.2.5/saferlmdb/) ⚡️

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
cargo install ordinary

## ordinary daemon
cargo install ordinaryd
```

Optionally [install](./scripts/install/binaryen) Binaryen `wasm-opt`.

### Build

An example project.

```sh
ordinary build ./examples/static -vv
```

### Run

As standalone.

```sh
ordinaryd app \
    --project-dir ./examples/static \
    --port 8080 \
    --insecure \
    --insecure-cookies \
    --stdio-logs \
    --log-level debug \
    --log-ips \
    --log-headers \
    --log-size
```

## Using Containers

Build the image.

```sh
docker build -t ordinaryd .
```

Run the image (after `ordinary build -p ./examples/static`).

```sh
docker run -p 8080:80 -v ./examples/static:/ordinaryd/project:ro ordinaryd
```

Features

- Single or multi-tenant daemon configuration
- Support for CNAMEs with built-in DNS record validation
- Templates compiled and validated at build time
- Rust and JavaScript language support for Actions (more to come)
- HTTP and pre-compressed, server-side persisted caching
- Client-side events using the beacon API

## Documentation

- [`ordinary`](core/apps/cli/docs/cli-reference.md)
- [`ordinaryd`](core/apps/daemon/docs/cli-reference.md)

## Security

- Automatic TLS with Let's Encrypt
- Strict Content Security Policy with reports on by default
- Route-level CSP, CORS, timeout and caching configuration
- Templates escape runtime string values by default
- Actions and Templates can only access host fns allocated by the App Server
- Doubly-signed tokens for all API interaction
- Time-based one-time passcode MFA