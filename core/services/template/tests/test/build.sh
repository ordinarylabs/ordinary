cargo build --target wasm32-wasip2 --release --manifest-path .ordinary/test/bindgen/Cargo.toml

cargo build --target wasm32-wasip2 --release --manifest-path component/Cargo.toml

wac plug component/target/wasm32-wasip2/release/component.wasm \
  --plug .ordinary/test/bindgen/target/wasm32-wasip2/release/bindgen.wasm \
  -o .ordinary/test/component.wasm