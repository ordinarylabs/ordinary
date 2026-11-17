#!/usr/bin/env bash

set -eu -o pipefail

RELEASE_VERSION=${RELEASE_VERSION:-latest}
TARGETARCH=${TARGETARCH:-x86_64}

# normalize arch values
case $TARGETARCH in
    amd64)
        TARGETARCH=x86_64
        ;;
    arm64)
        TARGETARCH=aarch64
        ;;
    *)
        ;;
esac

RELEASE_BASE_URL="https://codeberg.org/ordinarylabs/Ordinary/releases/download/${RELEASE_VERSION}"
RELEASE_FILE_NAME="ordinaryd-${TARGETARCH}-unknown-linux-musl"

set -x

curl -fsSL -o ordinaryd-hash.sha256 "${RELEASE_BASE_URL}/${RELEASE_FILE_NAME}.zip.sha256"
curl -fsSL -o ordinaryd-release.zip "${RELEASE_BASE_URL}/${RELEASE_FILE_NAME}.zip"

echo "$(cat ordinaryd-hash.sha256 | awk '{ print $2 }') ordinaryd-release.zip" | sha256sum -cs -

unzip ordinaryd-release.zip -d .

mv "./release/${RELEASE_FILE_NAME}" ./ordinaryd
