<!--
Copyright (C) 2026-2027 The Ordinary Authors.

SPDX-License-Identifier: BSD-3-Clause
-->


# Reverse Proxy Example

This example demonstrates both path-based proxying -- where the primary app is delegating a
subpath to resolve the external resource -- and whole-domain proxying -- where one domain points
all the traffic it receives to another resource.

## Overview

In the [`ordinary.json`](ordinary.json), you can see that we have two proxy rules:

```jsonc
// ordinary.json
// ...
"hosts": {
   "host.example.com": {
      "domain": "proxy.example.com",
      "https_port": 8443,
      "http_port": 8080
   }
},
"http": {
    "proxies": [
      {
        "path": "/ordinarylabs/{*path}",
        "target": "https://ordinarylabs.io"
      },
      {
        "domain": "ordinary.proxy.example.com",
        "port": 8444,
        "target": "https://ordinary.host"
     }
  ]
}
// ...
```

The first points all traffic from `https://localhost:8443/ordinarylabs/{*path}` or 
`https://proxy.example.com/ordinarylabs/{*path}` to `https://ordinarylabs.io`.

The second one points all traffic from `https://ordinary.proxy.example.com` 
or `https://localhost:8444` to `https://ordinary.host`.

## Start

```sh
ordinary app start -p examples/proxy -dv --log-headers --danger-dns-no-verify
```

```sh
## -k is to not verify the self-signed cert that is used in --provision=localhost mode
curl -k https://localhost:8443/ordinarylabs/.ordinary/schema
```

Visit `https://localhost:8444` and see that `https://ordinary.host` is being reverse proxied.

## License

Copyright 2026-2027 The Ordinary Authors

Licensed under [`BSD-3-Clause`](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/LICENSE)