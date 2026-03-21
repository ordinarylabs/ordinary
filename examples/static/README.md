<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

# Static Site Example

Includes:

- Assets
- Styles
- Templates

## Install

```sh
rustup target add wasm32-wasip1 wasm32-unknown-unknown

cargo install ordinary@0.6.0-pre.8
cargo install ordinaryd@0.6.0-pre.8
```

## Build

```sh
ordinary build ./examples/static -vv
```

## Start

```sh
ordinaryd app --project-dir ./examples/static --port 8080 --insecure
```

View at <http://localhost:8080>.

## License

Copyright 2026 Ordinary Labs, LLC

Licensed under the GNU `AGPLv3`: <https://www.gnu.org/licenses/agpl-3.0.html>