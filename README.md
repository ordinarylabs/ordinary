<!--
Copyright (C) 2026 The Ordinary Authors.

SPDX-License-Identifier: BSD-3-Clause
-->

![ORDINARY](./header.svg)

---

[![crates.io](https://img.shields.io/crates/v/ordinary.svg)](https://crates.io/crates/ordinary/0.14.0)
[![docs.rs](https://img.shields.io/docsrs/ordinary/0.14.0)](https://docs.rs/ordinary/0.14.0)
[![dependency status](https://deps.rs/crate/ordinary/0.14.0/status.svg)](https://deps.rs/crate/ordinary/0.14.0)
[![License: BSD-3-Clause](https://img.shields.io/badge/license-BSD--3--Clause-blue
)](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/LICENSE)

An installable platform: web server, cache, reverse proxy, auth provider, built-in telemetry, attached database, and universal runtime, all rolled into one.

[![made by hand](./made-by-hand.svg)](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/CONTRIBUTING.md#ai-policy)

## Details

- Storage built atop [LMDB](https://docs.rs/saferlmdb/latest/saferlmdb/) ⚡️
- Host and App servers written in [Rust](https://rust-lang.org) 🦀
- Guest code execution sandboxed using [WebAssembly](https://docs.rs/wasmtime/latest/wasmtime/) 🕸️
- Authentication extends the [OPAQUE](https://docs.rs/opaque-ke/latest/opaque_ke/) protocol 🔐

## Supported Languages

Language-specific bindings to app & host functionality are generated for each supported language, based on function/extension configuration. 

### Host Extensions

- Rust

### App Functions

- Rust
- C
- Go
- Lua
- JavaScript/TypeScript

## Structure

```
| Host 🛠️ (host.example.com)
    | auth 🔒
    | telemetry 📊
    | extensions 🔌
    | deployment 🏗️
| App 🌐 (app.example.com)
    | auth 🔒
    | functions 🎬
    | storage 💾
        | secrets 🔑
        | database 🗄
        | assets 🖼️
        | cache ⏳️
```

## Features

- Automatic TLS with Let's Encrypt
- OpenID Connect (OIDC) based authentication
- Strict Content Security Policy with reports on by default
- Route-level CSP, CORS, timeout and caching configuration
- Client-signed tokens for all API interaction
- Time-based one-time passcode MFA
- Single or multi-tenant daemon configuration
- Support for CNAMEs with built-in DNS record validation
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
git clone https://codeberg.org/ordinarylabs/ordinary.git

## install CLI
cargo install --path ordinary/crates/apps/cli

## install daemon (can take a bit)
cargo install --path ordinary/crates/apps/daemon 
```

## Contributing

Ordinary is **open-source software** licensed under the **BSD-3-Clause**.
We welcome contributions and help from anyone who wants to improve the 
project.

Please refer to our [`CODE_OF_CONDUCT.md`](https://codeberg.org/ordinarylabs/code-of-conduct/src/branch/main/CODE_OF_CONDUCT.md)
and [`CONTRIBUTING.md`](https://codeberg.org/ordinarylabs/ordinary/src/branch/main/CONTRIBUTING.md) as you're getting started.

See also: our ['AI' policy](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/CONTRIBUTING.md#ai-policy).

_It is assumed that unless stated otherwise all submissions/contributions are licensed under the [`BSD-3-Clause`](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/LICENSE)_

## Mirrors

These additional mirrors are provided for convenience in the case that the primary forge is down or some property
of your system expects that you primarily engage with a specific forge.

Currently, only the [Codeberg](https://codeberg.org/ordinarylabs/ordinary) mirror is monitored for new issues and pull requests.

- [Codeberg](https://codeberg.org/ordinarylabs/ordinary)
- [tangled](https://tangled.org/ordinarylabs.tngl.sh/ordinary)
- [GitLab](https://gitlab.com/ordinarylabs/ordinary)
- [GitHub](https://github.com/ordinarylabs/ordinary)

## Social

- Mastodon: <a rel="me" href="https://ordinary.so/@ordinary">@ordinary</a>

## License

Copyright 2026 The Ordinary Authors

Licensed under [`BSD-3-Clause`](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/LICENSE)

## Security

THIS CODE HAS NOT BEEN AUDITED OR REVIEWED. USE AT YOUR OWN RISK.

Refer to the [SECURITY.md](https://codeberg.org/ordinarylabs/ordinary/src/branch/main/SECURITY.md).