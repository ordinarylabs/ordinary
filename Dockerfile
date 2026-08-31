# Copyright (C) 2026 The Ordinary Authors.
#
# SPDX-License-Identifier: BSD-3-Clause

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
