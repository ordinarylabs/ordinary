# Static Site Example

Includes:

- Assets
- Styles
- Templates

## Install

```sh
rustup target add wasm32-wasip1 wasm32-unknown-unknown

cargo install ordinary
cargo install ordinaryd
```

## Build

```sh
ordinary build ./examples/static -vv
```

## Start

```sh
ordinaryd app \
    --project-dir ./examples/static \
    --log-headers \
    --stdio-logs \
    --port 8081 \
    --insecure \
    --log-level debug
```