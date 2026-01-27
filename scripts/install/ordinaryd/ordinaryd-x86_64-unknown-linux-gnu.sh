#!/bin/sh

set -e
set -x

curl -LO https://codeberg.org/ordinarylabs/Ordinary/releases/download/v0.5.45/ordinaryd-x86_64-unknown-linux-gnu

sudo mv -f ordinaryd-x86_64-unknown-linux-gnu /usr/local/bin/ordinaryd
sudo chmod +x /usr/local/bin/ordinaryd
