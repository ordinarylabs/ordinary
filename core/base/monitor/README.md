<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

# Ordinary Monitor

[![crates.io](https://img.shields.io/crates/v/ordinary-monitor.svg)](https://crates.io/crates/ordinary-monitor/0.10.0)
[![docs.rs](https://img.shields.io/docsrs/ordinary-monitor/0.10.0)](https://docs.rs/ordinary-monitor/0.10.0)
[![dependency status](https://deps.rs/crate/ordinary-monitor/0.10.0/status.svg)](https://deps.rs/crate/ordinary-monitor/0.10.0)
[![License: AGPL v3](https://img.shields.io/badge/License-AGPL_v3-blue.svg)](https://www.gnu.org/licenses/agpl-3.0)

Monitor for Ordinary.

## Future

The following structure is a WIP concept for how to more efficiently store and query traces, spans, and events.

### JSON Lines

```json lines
// "rid" is propagated from the `x-request-id` header
// "cid" is propagated from the `x-correlation-id` header (if present)
// "attrs" are the arbitrary k/v pairs
// NOTE: trace ids are what should be sent on requests as the `x-correlation-id`  
{ "id": "uuid", "ts": "TIMESTAMP", "knd": { "start": { "rid": "uuid", "cid": "uuid|null", "attrs": "JSON" } } }
// "tid" is the trace id for the trace this span is a part of 
// "pid" is parent span id (if not root)
// "lvl" is the span level
// "attrs" are the arbitrary k/v pairs
{ "id": "uuid", "ts": "TIMESTAMP", "knd": { "open": { "tid": "uuid", "pid": "uuid|null", "lvl": "LEVEL", "attrs": "JSON" } } }
// "tid" is same as span
// "sid" is parent span for this event (if it has one)
// "lvl" is the span level
// "attrs" are the arbitrary k/v pairs
{ "id": "uuid", "ts": "TIMESTAMP", "knd": { "evt": { "tid": "uuid", "sid": "uuid|null", "lvl": "LEVEL", "attrs": "JSON" } } }
// closes a span
{ "id": "uuid", "ts": "TIMESTAMP", "knd": "close" }
// ends a trace
{ "id": "uuid", "ts": "TIMESTAMP", "knd": "end" }
```

### `SQLite` Tables

- `traces` (`id` TEXT, `attrs` JSONB | NULL, `request_id` TEXT, `correlation_id` TEXT | NULL, `start` TEXT, `end` TEXT, `files` JSONB ARRAY)
  - insert on `start`
  - update on `end`
- `spans`  (`id` TEXT, `attrs` JSONB | NULL, `trace_id` TEXT, `parent_id` TEXT, `level` TEXT, `open` TEXT, `close` TEXT, `files` JSONB ARRAY)
  - insert on `open`
  - update on `close`
- `events` (`id` TEXT, `attrs` JSONB | NULL, `trace_id` TEXT, `span_id` TEXT, `level` TEXT, `timestamp` TEXT, `file` TEXT)
  - insert on `evt`

Long-term the intention is also to switch away from `tantivy` and just use `SQLite`'s FTS5 extension where
full-text search is needed.

## License

Copyright 2026 Ordinary Labs, LLC

Licensed under the GNU `AGPLv3`: <https://www.gnu.org/licenses/agpl-3.0.html>