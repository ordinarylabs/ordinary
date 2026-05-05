#!/bin/sh

# Copyright (C) 2026 Ordinary Labs, LLC.
#
# SPDX-License-Identifier: AGPL-3.0-only

set -e
set -x

curl -LO https://github.com/WebAssembly/binaryen/releases/download/version_129/binaryen-version_129-aarch64-linux.tar.gz

tar -xzvf binaryen-version_129-aarch64-linux.tar.gz

mkdir -p ~/.ordinary/lib
mkdir -p ~/.ordinary/bin

mv -f binaryen-version_129/lib/libbinaryen.dylib ~/.ordinary/lib
mv -f binaryen-version_129/bin/wasm-opt ~/.ordinary/bin

rm binaryen-version_129-aarch64-linux.tar.gz
rm -rf binaryen-version_129

chmod +x ~/.ordinary/bin/wasm-opt
