<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

# Integration Logging

Integration logs have a few properties that make them easy to isolate for querying. Using the `Http` protocol config as an example each call to the integration will produce a request and response log.

## Examples

In both of the following examples, we see that our integration is called by an Action with the index of `0` and name of `test_act` (span name `act`).
We can also see that our integration is itentifiable by a span name `int` with an index of `0` and name of `test_int`.

### Request

```jsonc
{
  "ts": "2026-06-26T21:11:45.740180Z",
  "lvl": "INFO",
  "spn": {
    "app": {
      "_": 0,
      "domain": "example.com",
      "host": "localhost:4433",
      "ip": "::1",
      "path": "/test",
      "rid": "c2f809c1-c75b-4353-9c36-227fad3e9ecd"
    },
    "act": {
      "_": 1,
      "i": 0,
      "nm": "test_act",
      "tgr": "Json"
    },
    "int": {
      "_": 2,
      "i": 0,
      "nm": "test_int"
    },
    "http": {
      "_": 3,
      "cid": "140707fc-ee10-4590-9f7c-89a83488b71a",
      "host": "jsonplaceholder.typicode.com",
      "path": "/posts",
      "rid": "1d12e068-b04d-4dfd-b177-6abeb230d26b"
    }
  },
  "fld": {
    "headers": {
      "content-type": "application/json; charset=UTF-8",
      "ordinary": "example.com; int; test_int; 0",
      "user-agent": "ordinaryd/0.10.2 (macOS)",
      "x-correlation-id": "140707fc-ee10-4590-9f7c-89a83488b71a",
      "x-request-id": "1d12e068-b04d-4dfd-b177-6abeb230d26b"
    },
    "msg": "req",
    "method": "POST"
  }
}
```

### Response

```jsonc
{
  "ts": "2026-06-26T21:11:45.893266Z",
  "lvl": "INFO",
  "spn": {
    "app": {
      "_": 0,
      "domain": "integration.com",
      "host": "localhost:4433",
      "ip": "::1",
      "path": "/test",
      "rid": "c2f809c1-c75b-4353-9c36-227fad3e9ecd"
    },
    "act": {
      "_": 1,
      "i": 0,
      "nm": "test_act",
      "tgr": "Json"
    },
    "int": {
      "_": 2,
      "i": 0,
      "nm": "test_int"
    },
    "http": {
      "_": 3,
      "cid": "140707fc-ee10-4590-9f7c-89a83488b71a",
      "host": "jsonplaceholder.typicode.com",
      "path": "/posts",
      "rid": "1d12e068-b04d-4dfd-b177-6abeb230d26b"
    }
  },
  "fld": {
    "headers": {
      "content-length": "75",
      "content-type": "application/json; charset=utf-8",
      // truncated ...
    },
    "latency": "153ms",
    "msg": "res",
    "status": 201,
    "version": "HTTP/2.0"
  }
}
```