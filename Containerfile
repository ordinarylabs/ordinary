# Copyright (C) 2026 The Ordinary Authors.
#
# SPDX-License-Identifier: BSD-3-Clause

FROM rust:1.100.0-alpine AS builder

RUN apk --no-cache add bash curl git unzip

WORKDIR /build

ARG TARGETARCH
ARG RELEASE_VERSION=latest

COPY container/build/fetch-release.sh .
RUN ./fetch-release.sh

FROM alpine:3.24

RUN apk --no-cache add bash

ENV ORDINARYD_HOME="/opt/ordinary"

RUN set -eux; \
  addgroup -g 1000 ordinary; \
  adduser -u 1000 -D -G ordinary -h /opt/ordinary -s /bin/bash ordinary

ENV ORDINARYD_DATA_DIR="$ORDINARYD_HOME/share"

USER ordinary

RUN mkdir -p "$ORDINARYD_DATA_DIR" "$ORDINARYD_HOME/bin"

WORKDIR "$ORDINARYD_HOME"
COPY --chown=ordinary:ordinary --chmod=755 --from=builder /build/ordinaryd ./bin
COPY --chown=ordinary:ordinary --chmod=755 container/entrypoint.sh ./bin

ENV ORDINARYD_HTTPS_PORT="8443"
ENV ORDINARYD_HTTP_PORT="8080"

EXPOSE ${ORDINARYD_HTTP_PORT} ${ORDINARYD_HTTPS_PORT}

VOLUME [ "$ORDINARYD_DATA_DIR" ]
ENTRYPOINT [ "./bin/entrypoint.sh" ]
