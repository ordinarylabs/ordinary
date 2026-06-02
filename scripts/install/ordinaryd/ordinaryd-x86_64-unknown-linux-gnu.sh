#!/bin/sh

# Copyright (C) 2026 Ordinary Labs, LLC.
#
# SPDX-License-Identifier: AGPL-3.0-only

set -e
set -x

curl -LO https://codeberg.org/ordinarylabs/Ordinary/releases/download/v0.6.0-pre.14/ordinaryd-x86_64-unknown-linux-gnu.zip

unzip ordinaryd-x86_64-unknown-linux-gnu.zip
sudo mv -f release/ordinaryd-x86_64-unknown-linux-gnu /usr/local/bin/ordinaryd
sudo chmod +x /usr/local/bin/ordinaryd
sudo setcap 'cap_net_bind_service=+eip' /usr/local/bin/ordinaryd
