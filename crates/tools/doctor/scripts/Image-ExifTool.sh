#!/bin/sh

# Copyright (C) 2026 Ordinary Labs, LLC.
#
# SPDX-License-Identifier: AGPL-3.0-only

set -e
set -x

curl -LO https://sourceforge.net/projects/exiftool/files/Image-ExifTool-13.58.tar.gz

tar -xzvf Image-ExifTool-13.58.tar.gz

mkdir -p ~/.ordinary/bin

mv Image-ExifTool-13.58 ~/.ordinary/bin/exiftool

rm Image-ExifTool-13.58.tar.gz
