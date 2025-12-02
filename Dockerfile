FROM rust:1.90-bookworm AS builder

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

COPY ./crates/ ./crates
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

# todo: specify a mounted --data-dir
CMD ["./ordinaryd", "--project-dir", "project", "--port", "80", "--insecure", "--log-headers", "--stdio-logs", "--log-ips", "--log-size"]