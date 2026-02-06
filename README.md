# Ordinary

[![crates.io](https://img.shields.io/crates/v/ordinary.svg)](https://crates.io/crates/ordinary)
[![docs.rs](https://docs.rs/ordinary/badge.svg)](https://docs.rs/ordinary/)
[![dependency status](https://deps.rs/crate/ordinary/0.5.50/status.svg)](https://deps.rs/crate/ordinary)
[![License: AGPL v3](https://img.shields.io/badge/License-AGPL_v3-blue.svg)](https://www.gnu.org/licenses/agpl-3.0)

A web server, CMS, asset manager, proxy, content cache, auth provider,
relational database, ORM, edge runtime, and observability platform, all rolled into one.

*(or at least that's the goal...)*

## Details

- API and App servers written in Rust 🦀
- Authentication extends the OPAQUE protocol 🔐
- Monitor log indexing leverages tantivy 🐎
- Templates and Actions sandboxed as WASM 🕸️
- Storage components built on LMDB ⚡️

## Security Features

- Automatic TLS with Let's Encrypt
- Strict Content Security Policy with reports on by default
- Route-level CSP, CORS, timeout and caching configuration
- Templates escape runtime string values by default
- Actions and Templates can only access host fns allocated by the App Server
- Doubly-signed tokens for all API interaction
- Time-based one-time passcode MFA

## `ordinaryd` Features

- Single or multi-tenant daemon configuration
- Support for CNAMEs with built-in DNS record validation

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
    | obfuscation 📦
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
## ordinary executables
cargo install ordinary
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
ordinaryd --project-dir ./examples/static --port 8080 --insecure --insecure-cookies --stdio-logs --log-level debug --log-ips --log-headers --log-size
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