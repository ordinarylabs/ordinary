#!/bin/sh

set -e
set -x

# generate docs
cargo run -p ordinary --features docs
cargo run -p ordinaryd --features docs

# publish
cargo publish -p insightful --allow-dirty --no-verify
cargo publish -p notatype --allow-dirty --no-verify
cargo publish -p configinator --allow-dirty --no-verify
cargo publish -p scramblr --allow-dirty --no-verify
cargo publish -p certifiably --allow-dirty --no-verify
cargo publish -p cbwaw --allow-dirty --no-verify
cargo publish -p hammertime --allow-dirty --no-verify
cargo publish -p hydrospanner --allow-dirty --no-verify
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
