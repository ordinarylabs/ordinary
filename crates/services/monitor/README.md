<!--
Copyright (C) 2026 The Ordinary Authors.

SPDX-License-Identifier: BSD-3-Clause
-->

# Ordinary Monitor

[![crates.io](https://img.shields.io/crates/v/ordinary-monitor.svg)](https://crates.io/crates/ordinary-monitor/0.14.0)
[![docs.rs](https://img.shields.io/docsrs/ordinary-monitor/0.14.0)](https://docs.rs/ordinary-monitor/0.14.0)
[![dependency status](https://deps.rs/crate/ordinary-monitor/0.14.0/status.svg)](https://deps.rs/crate/ordinary-monitor/0.14.0)
[![License: BSD-3-Clause](https://img.shields.io/badge/license-BSD--3--Clause-blue
)](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/LICENSE)

Monitor for Ordinary.

<a href="https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/CONTRIBUTING.md#ai-policy"><img alt="made by hand" src="https://codeberg.org/ordinarylabs/Ordinary/raw/branch/main/made-by-hand.svg" height="120px" /></a>

## Future

The following structure is a WIP concept for how to more efficiently store and query traces, spans, and events.

### JSON Lines

```json lines
// "pid" is the process id for ordinaryd
// "rid" is propagated from the `x-request-id` header
// "cid" is propagated from the `x-correlation-id` header (if present)
// "fld" are the arbitrary k/v pairs
// NOTE: trace ids are what should be sent on requests as the `x-correlation-id`  
{ "id": "uuid", "ts": "TIMESTAMP", "rec": { "start": { "pid": 123, "rid": "uuid", "cid": "uuid|null", "fld": "JSON" } } }
// "tid" is the trace id for the trace this span is a part of 
// "pid" is parent span id (if not root)
// "lvl" is the span level
// "fld" are the arbitrary k/v pairs
{ "id": "uuid", "ts": "TIMESTAMP", "rec": { "open": { "tid": "uuid", "pid": "uuid|null", "lvl": "LEVEL", "fld": "JSON" } } }
// "tid" is same as span
// "sid" is parent span for this event (if it has one)
// "lvl" is the span level
// "fld" are the arbitrary k/v pairs
{ "id": "uuid", "ts": "TIMESTAMP", "rec": { "evt": { "tid": "uuid", "sid": "uuid|null", "lvl": "LEVEL", "fld": "JSON" } } }
// closes a span
{ "id": "uuid", "ts": "TIMESTAMP", "rec": "close" }
// ends a trace
{ "id": "uuid", "ts": "TIMESTAMP", "rec": "end" }
```

### `SQLite` Tables

- `traces` (`id` TEXT, `fields` JSONB | NULL, `request_id` TEXT, `correlation_id` TEXT | NULL, `start` TEXT, `end` TEXT, `files` JSONB ARRAY)
  - insert on `start`
  - update on `end`
- `spans`  (`id` TEXT, `fields` JSONB | NULL, `trace_id` TEXT, `parent_id` TEXT, `level` TEXT, `open` TEXT, `close` TEXT, `files` JSONB ARRAY)
  - insert on `open`
  - update on `close`
- `events` (`id` TEXT, `fields` JSONB | NULL, `trace_id` TEXT, `span_id` TEXT, `level` TEXT, `timestamp` TEXT, `file` TEXT)
  - insert on `evt`

Long-term the intention is to use `SQLite`'s FTS5 extension where full-text search is needed.

An inverted index relating `x-request-id`s and `x-correlation-id`s back to `trace_id`s will be necessary. `rid` and `cid` should be `UUIDv4`
but `event_id`s, `span_id`s and `trace_id`s should all be `UUIDv7`.

## License

Copyright 2026 The Ordinary Authors

Licensed under [`BSD-3-Clause`](https://codeberg.org/ordinarylabs/Ordinary/src/branch/main/LICENSE)