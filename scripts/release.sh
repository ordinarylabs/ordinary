#!/bin/sh

cross build --release --target x86_64-unknown-linux-gnu -p ordinaryd
cross build --release --target aarch64-unknown-linux-gnu -p ordinaryd

mkdir -p release

mv ./target/x86_64-unknown-linux-gnu/release/ordinaryd ./release/ordinaryd-x86_64-unknown-linux-gnu
mv ./target/aarch64-unknown-linux-gnu/release/ordinaryd ./release/ordinaryd-aarch64-unknown-linux-gnu
