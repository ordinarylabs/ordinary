# Ordinary CLI

[![crates.io](https://img.shields.io/crates/v/ordinary.svg)](https://crates.io/crates/ordinary)
[![docs.rs](https://docs.rs/ordinary/badge.svg)](https://docs.rs/ordinary/)
[![dependency status](https://deps.rs/crate/ordinary/latest/status.svg)](https://deps.rs/crate/ordinary)
[![License: AGPL v3](https://img.shields.io/badge/License-AGPL_v3-blue.svg)](https://www.gnu.org/licenses/agpl-3.0)

Commandline tools for the Ordinary ecosystem.

## Installation

`cargo`

```sh
cargo install ordinary
cargo install ordinaryd
cargo install wasm-bindgen-cli
cargo install wasm-opt
```

## Quick Start

Create and build new project `example.com`.

```
ordinary new . example.com && ordinary build example.com
```

Run new project at http://localhost:8080.

```
ordinaryd --project-dir example.com --port 8080 --insecure --stdio-logs --log-headers --log-level debug
```