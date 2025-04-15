# Template

Template engine for Ordinary Framework.

## Build

```sh
RUSTFLAGS='--cfg getrandom_backend="wasm_js"' wasm-pack build --target web --release --out-dir ../admin/public/pkg
```