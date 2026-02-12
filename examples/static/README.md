# Static Site Example

Includes:

- Assets
- Styles
- Templates

## Install

```sh
rustup target add wasm32-wasip1 wasm32-unknown-unknown

cargo install ordinary@0.6.0-pre.1
cargo install ordinaryd@0.6.0-pre.1
```

## Build

```sh
ordinary build ./examples/static -vv
```

## Start

```sh
ordinaryd app --project-dir ./examples/static --port 8080 --insecure
```

View at <http://localhost:8080>.