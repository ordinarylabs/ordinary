# Copyright (C) 2026 Ordinary Labs, LLC.
#
# SPDX-License-Identifier: AGPL-3.0-only

FROM rust:1.98.0-alpine AS builder

WORKDIR /ordinaryd

COPY .cargo/ ./.cargo
COPY crates/ ./crates
COPY ./Cargo.toml ./

RUN cargo build --release -p ordinaryd

FROM alpine:latest

WORKDIR /ordinaryd
COPY --from=builder /ordinaryd/target/release/ordinaryd /usr/local/bin/ordinaryd

EXPOSE 80

CMD ["/usr/local/bin/ordinaryd", "app", "--project", "project", "--port", "80", "--insecure", "--insecure-cookies", "--stdio-logs", "--log-level", "debug", "--log-ips", "--log-headers", "--log-size"]
