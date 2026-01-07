#!/bin/sh

## install rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y

## add wasm components
rustup target add wasm32-wasip1 wasm32-unknown-unknown

## install cc linker components
sudo apt update && sudo apt install build-essential

## install wasm bindgen cli
cargo install wasm-bindgen-cli

## install wasm opt
cargo install wasm-opt

## build examples/static
cargo run --release -p ordinary build ./examples/static

## run as standalone
cargo run --release -p ordinaryd -- --project-dir ./examples/static --log-headers --insecure

## init multi
cargo run --release -p ordinaryd -- --init --password '<password>' --environment production --admin-domain <admin.example.com> --admin-contacts you@admin.example.com --provision production --port 443 --redirect-port 80 --storage-size 10000000 --log-headers --json-logs --stdio-logs --with-span-timing --log-ips --log-size

## run multi
cargo run --release -p ordinaryd -- --environment production --admin-domain <admin.example.com> --admin-contacts you@admin.example.com --provision production --port 443 --redirect-port 80 --storage-size 10000000 --log-headers --json-logs --stdio-logs --with-span-timing --log-ips --log-size