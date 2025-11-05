#!/bin/sh

## install rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y

## add wasm components
rustup target add wasm32-wasip1 wasm32-unknown-unknown

## build examples/static
cargo run --release -p ordinary build ./examples/static

## run as standalone
cargo run --release -p ordinaryd -- --project-dir ./examples/static --log-headers --insecure