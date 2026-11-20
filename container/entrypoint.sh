#!/usr/bin/env bash

set -eu -o pipefail

set -x

ORDINARYD_COMMAND="${ORDINARYD_HOME}/bin/ordinaryd"

ORDINARYD_PROVISION=${ORDINARYD_PROVISION:-"staging"}
ORDINARYD_HTTP_PORT=${ORDINARYD_HTTP_PORT:-"8080"}
ORDINARYD_HTTPS_PORT=${ORDINARYD_HTTPS_PORT:-"8443"}

# TODO: this default behavior isn't ideal, as someone could configure a cert
#       for a .localhost domain, but this does prevent ordinary from trying
#       to acquire a Let's Encrypt cert for the domain
ORDINARYD_DOMAIN=${ORDINARYD_DOMAIN:-"ordinary.example.localhost"}
if [[ "$ORDINARYD_DOMAIN" == *.localhost ]]; then
  OPTIONAL_PARAMS+=( --insecure)
fi

set -u

if [ -z "$(find "$ORDINARYD_DATA_DIR" -mindepth 1 -maxdepth 1)" ]; then
    "$ORDINARYD_COMMAND" init \
      --data-dir "$ORDINARYD_DATA_DIR" \
      --password "$ORDINARYD_PASSWORD" \
      "$ORDINARYD_DOMAIN"
fi

"$ORDINARYD_COMMAND" host \
  --project "${ORDINARYD_DATA_DIR}/hosts/${ORDINARYD_DOMAIN}" \
  --http-port "$ORDINARYD_HTTP_PORT" \
  --https-port "$ORDINARYD_HTTPS_PORT" \
  --data-dir "$ORDINARYD_DATA_DIR" \
  "${OPTIONAL_PARAMS[@]}"
