#!/bin/sh

# build `ordinaryd` server
cross build --release --target x86_64-unknown-linux-gnu -p ordinaryd
cross build --release --target aarch64-unknown-linux-gnu -p ordinaryd

# build `ordinary` CLI
cross build --release --target x86_64-unknown-linux-gnu -p ordinary
cross build --release --target aarch64-unknown-linux-gnu -p ordinary