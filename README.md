# Ordinary

[![crates.io](https://img.shields.io/crates/v/ordinary.svg)](https://crates.io/crates/ordinary)
[![dependency status](https://deps.rs/crate/ordinary/latest/status.svg)](https://deps.rs/crate/ordinary)
[![License: AGPL v3](https://img.shields.io/badge/License-AGPL_v3-blue.svg)](https://www.gnu.org/licenses/agpl-3.0)

A web server, CMS, asset manager, proxy, content cache, auth provider,
relational database, ORM, edge runtime, and observability platform, all rolled into one.

*(or at least that's the goal...)*

## Features

...

## Structure

```
| ordinaryd 🌐 (host.example.com)
    | auth 🔒
    | api 🛠️
    | monitor 📊
    | apps 🕸️ (you.example.com)
        | templates 📄
        | assets 🖼️
        | content 🔤
        | auth 🔒
        | storage 💾
        | actions 🎬
        | integrations 🔗
        
| app client 📱
    | templates 📄
    | assets 🖼️
    | events 🪵
    | flags 🚩
    | auth 🔒
    | actions 🎬
    | obfuscation 🔐
```

## Getting Started

### Install

Install Rust and WebAssembly components.

```sh
## rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

```sh
## wasm components
rustup target add wasm32-wasip1 wasm32-unknown-unknown
```

Install the `ordinary` CLI and `ordinaryd` server.

```sh
## ordinary executables
cargo install ordinary
cargo install ordinaryd
```

Optionally [install](./scripts/install/binaryen) Binaryen `wasm-opt`.

### Build

Build the example project.

```sh
ordinary build ./examples/static -vv
```

### Run

Run the example standalone.

```sh
ordinaryd --project-dir ./examples/static --port 8080 --insecure --insecure-cookies --stdio-logs --log-level debug --log-ips --log-headers --log-size
```

## Using Containers

Build the image.

```sh
docker build -t ordinaryd .
```

Run the image (after `ordinary build ./examples/static`).

```sh
docker run -p 8080:80 -v ./examples/static:/ordinaryd/project:ro ordinaryd
```