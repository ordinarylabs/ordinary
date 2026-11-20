# Copyright (C) 2026 The Ordinary Authors.
#
# SPDX-License-Identifier: BSD-3-Clause

FROM alpine:3.24 AS fetcher

RUN apk --no-cache add bash curl unzip

WORKDIR /build

ARG TARGETARCH
ARG RELEASE_VERSION=latest

COPY container/build/fetch-release.sh .
RUN ./fetch-release.sh

FROM rust:1-alpine3.24 as builder

# git is used to get the SHA
RUN apk --no-cache add git

WORKDIR /build

# only copy what is needed to successfully build
COPY ./.git/ ./.git
COPY ./.cargo/ ./.cargo
COPY ./crates/ ./crates
COPY ./Cargo.toml ./

ARG TARGETARCH

RUN cargo build -p ordinaryd

FROM alpine:3.24 as base

RUN apk --no-cache add bash

ENV ORDINARYD_HOME="/opt/ordinary"

RUN set -eux; \
  addgroup -g 1000 ordinary; \
  adduser -u 1000 -D -G ordinary -h /opt/ordinary -s /bin/bash ordinary

ENV ORDINARYD_DATA_DIR="$ORDINARYD_HOME/share"

USER ordinary

RUN mkdir -p "$ORDINARYD_DATA_DIR" "$ORDINARYD_HOME/bin"

WORKDIR "$ORDINARYD_HOME"
COPY --chown=ordinary:ordinary --chmod=755 container/entrypoint.sh ./bin

ENV ORDINARYD_HTTPS_PORT="8443"
ENV ORDINARYD_HTTP_PORT="8080"

EXPOSE ${ORDINARYD_HTTP_PORT} ${ORDINARYD_HTTPS_PORT}

VOLUME [ "$ORDINARYD_DATA_DIR" ]
ENTRYPOINT [ "./bin/entrypoint.sh" ]

# the release target relies on the latest published release, which may produce
# surprising results if invoked from a working copy that includes breaking
# changes for ordinaryd (which may happen pre-1.0)
from base as release

WORKDIR "$ORDINARY_HOME"

COPY --chown=ordinary:ordinary --chmod=755 --from=fetcher /build/ordinaryd ./bin

from base as working

WORKDIR "$ORDINARY_HOME"

COPY --chown=ordinary:ordinary --chmod=755 --from=builder /build/target/debug/ordinaryd ./bin
