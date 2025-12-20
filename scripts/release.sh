#!/bin/sh

set -e
set -x

## preflight checks
#cargo clippy --fix --allow-dirty
#cargo fmt
#cargo test
#
## build artifacts
#cargo build --release
#cross build --release --target x86_64-unknown-linux-gnu -p ordinaryd
#cross build --release --target aarch64-unknown-linux-gnu -p ordinaryd

# copy artifacts to ./release
platform=$(rustc -vV | sed -n 's|host: ||p')

mkdir -p release

# ordinary (cli)
cp ./target/release/ordinary ./release/ordinary-"$platform"

# ordinaryd (daemon)
cp ./target/release/ordinaryd ./release/ordinaryd-"$platform"
cp ./target/x86_64-unknown-linux-gnu/release/ordinaryd ./release/ordinaryd-x86_64-unknown-linux-gnu
cp ./target/aarch64-unknown-linux-gnu/release/ordinaryd ./release/ordinaryd-aarch64-unknown-linux-gnu

# publish
cargo publish -p insightful --allow-dirty --no-verify
cargo publish -p notatype --allow-dirty --no-verify
cargo publish -p configinator --allow-dirty --no-verify
cargo publish -p scramblr --allow-dirty --no-verify
cargo publish -p certifiably --allow-dirty --no-verify
cargo publish -p cbwaw --allow-dirty --no-verify
cargo publish -p hammertime --allow-dirty --no-verify
cargo publish -p stewball --allow-dirty --no-verify
cargo publish -p gobetween --allow-dirty --no-verify
cargo publish -p startmeup --allow-dirty --no-verify
cargo publish -p stencilr --allow-dirty --no-verify
cargo publish -p skyhook --allow-dirty --no-verify
cargo publish -p godfather --allow-dirty --no-verify
cargo publish -p itsalive --allow-dirty --no-verify
cargo publish -p moar --allow-dirty --no-verify
cargo publish -p ordinaryd --allow-dirty --no-verify
cargo publish -p ordinary --allow-dirty --no-verify
