set -e
set -x

mkdir -p .ordinary/{{ name }}/templates/csp

if [ -d templates ]; then
  cd templates

  for file in *.html; do
      if [ -f "$file" ]; then
          ordinary utils html minify "$file" --out ../.ordinary/{{ name }}/templates/"$file"
          ordinary utils html csp-hashes ../.ordinary/{{ name }}/templates/"$file" > ../.ordinary/{{ name }}/templates/csp/"$file"
      fi
  done

  cd ..
fi

# build the FFI guest function call bindings to a WASI component
cargo build --target wasm32-wasip2 --release --manifest-path .ordinary/{{ name }}/guest/Cargo.toml
# build the FFI application bridge call bindings to a WASI component
cargo build --target wasm32-wasip2 --release --manifest-path .ordinary/{{ name }}/bridge/Cargo.toml

# build the function WASI component
{% match toolchain %}
  {% when LanguageToolchain::Rs %}
cargo build --target wasm32-wasip2 --release --target-dir .ordinary/{{ name }}
mv .ordinary/{{ name }}/wasm32-wasip2/release/function.wasm .ordinary/{{ name }}/function.wasm
  {% when LanguageToolchain::C %}
wit-bindgen c .ordinary/{{ name }}/wit --out-dir .ordinary/{{ name }} --autodrop-borrows yes
~/.ordinary/wasi-sdk/bin/wasm32-wasip2-clang -o '.ordinary/{{ name }}/function.wasm' -mexec-model=reactor main.c .ordinary/{{ name }}/component.c .ordinary/{{ name }}/component_component_type.o
  {% when LanguageToolchain::Lua %}
CC_wasm32_wasip2=~/.ordinary/wasi-sdk/bin/clang CFLAGS_wasm32_wasip2=-fPIC CARGO_TARGET_WASM32_WASIP2_LINKER=~/.ordinary/wasi-sdk/bin/clang CARGO_TARGET_WASM32_WASIP2_RUSTFLAGS="-Clink-arg=-shared -Clink-self-contained=n" cargo build --manifest-path .ordinary/{{ name }}/runtime/Cargo.toml --target wasm32-wasip2 --release --target-dir .ordinary/{{ name }}
mv .ordinary/{{ name }}/wasm32-wasip2/release/function.wasm .ordinary/{{ name }}/function.wasm
ORDINARY_FUNCTION_NAME={{ name }} cargo run --release --manifest-path .ordinary/{{ name }}/builder/Cargo.toml
  {% when LanguageToolchain::Js %}
pnpm install
jco guest-types .ordinary/{{ name }}/wit --world-name 'ordinary:function/component@1.0.0' --strict -o types/generated
jco componentize src/component.js --wit .ordinary/{{ name }}/wit --world-name 'ordinary:function/component@1.0.0' --bundle --bundle-config rolldown.config.mjs -o .ordinary/{{ name }}/function.wasm --disable all
  {% when LanguageToolchain::Ts %}
pnpm install
jco guest-types .ordinary/{{ name }}/wit --world-name 'ordinary:function/component@1.0.0' --strict -o types/generated
jco componentize src/component.ts --wit .ordinary/{{ name }}/wit --world-name 'ordinary:function/component@1.0.0' --bundle --bundle-config rolldown.config.mjs -o .ordinary/{{ name }}/function.wasm --disable all
  {% when LanguageToolchain::Go %}
rm -rf pkg/imports
rm -rf pkg/exports/wit_exports
mkdir -p pkg/exports/wit_exports
componentize-go -d .ordinary/{{ name }}/wit/ -w 'ordinary:function/component' bindings --output pkg/imports --pkg-name pkg/imports --export-pkg-name pkg/exports --format
mv pkg/imports/wit_exports pkg/exports
cd pkg
go mod tidy
cd ..
cd component
go mod tidy
componentize-go -d ../.ordinary/{{ name }}/wit/ -w 'ordinary:function/component' build -o ../.ordinary/{{ name }}/function.wasm
cd ..
{% endmatch %}

# plug the bridge WASI component into the function WASI component
if wac plug .ordinary/{{ name }}/function.wasm \
  --plug .ordinary/{{ name }}/bridge/target/wasm32-wasip2/release/bridge.wasm \
  -o .ordinary/{{ name }}/function.wasm ; then
    echo no bridged components were used
fi

# plug the merged function<-bridge WASI component into the guest WASI component
wac plug .ordinary/{{ name }}/guest/target/wasm32-wasip2/release/guest.wasm \
  --plug .ordinary/{{name}}/function.wasm \
  -o .ordinary/{{ name }}/function.wasm