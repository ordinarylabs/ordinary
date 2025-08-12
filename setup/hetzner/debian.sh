#!/bin/sh

## install rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y

## add wasm components
rustup target add wasm32-wasip1 wasm32-unknown-unknown

## install cc linker components
sudo apt update && sudo apt install build-essential

## install wasm bindgen cli
cargo install wasm-bindgen-cli

## build ordinary.so
cargo run --release -p ordinary build ./ordinary.so

## run as standalone
cargo run --release -p ordinaryd -- --project-dir ./ordinary.so --log-headers --insecure