# Static Site Example

Includes:

- Assets
- Styles
- Templates

## Install

```sh
rustup target add wasm32-wasip1 wasm32-unknown-unknown

cargo install wasm-bindgen-cli
cargo install wasm-opt

cargo install ordinary
cargo install ordinaryd
```

## Build

```sh
ordinary --verbose build ./examples/static
```

## Start

```sh
ordinaryd --project-dir ./examples/static --log-headers --stdio-logs --port 8081 --insecure --log-level debug
```