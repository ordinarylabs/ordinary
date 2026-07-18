set -e
set -x

# build the FFI binding generation WASI component
cargo build --target wasm32-wasip2 --release --manifest-path .ordinary/{{ name }}/bindgen/Cargo.toml

# build the rendering WASI component
{%- if !eject %}
cargo build --target wasm32-wasip2 --release --manifest-path .ordinary/{{ name }}/component/Cargo.toml
{%- else %}
cargo build --target wasm32-wasip2 --release --manifest-path component/Cargo.toml
{%- endif %}

# compose the bindgen and rendering WASI components, producing the final component binary
{%- if !eject %}
wac plug .ordinary/{{ name }}/component/target/wasm32-wasip2/release/component.wasm \
{%- else %}
wac plug component/target/wasm32-wasip2/release/component.wasm \
{%- endif %}
  --plug .ordinary/{{ name }}/bindgen/target/wasm32-wasip2/release/bindgen.wasm \
  -o .ordinary/{{ name }}/component.wasm