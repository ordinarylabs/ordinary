# Example

## Develop

```
RUSTFLAGS='--cfg getrandom_backend="wasm_js"' wasm-pack build --target web --release --out-dir ./wasm --out-name client
```