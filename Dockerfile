# Copyright (C) 2026 Ordinary Labs, LLC.
#
# SPDX-License-Identifier: AGPL-3.0-only

FROM rust:1.92-bookworm AS builder

ENV USER=ordinaryd
ENV UID=10001

RUN adduser \
    --disabled-password \
    --gecos "" \
    --home "/nonexistent" \
    --shell "/sbin/nologin" \
    --no-create-home \
    --uid "${UID}" \
    "${USER}"

WORKDIR /ordinaryd

COPY core/ ./core
COPY ./Cargo.toml ./

RUN cargo build --release -p ordinaryd

FROM debian:bookworm-slim

COPY --from=builder /etc/passwd /etc/passwd
COPY --from=builder /etc/group /etc/group

WORKDIR /ordinaryd
RUN chown ordinaryd:ordinaryd /ordinaryd

COPY --from=builder /ordinaryd/target/release/ordinaryd .

USER ordinaryd:ordinaryd

EXPOSE 433

CMD [
    "./ordinaryd", "app",
    "--project-dir", "project",
    "--port", "80",
    "--insecure",
    "--insecure-cookies",
    "--stdio-logs",
    "--log-level", "debug",
    "--log-ips",
    "--log-headers",
    "--log-size"
]