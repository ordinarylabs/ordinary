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
// "uid" is upstream id and propagated from the `x-correlation-id` header (if present)
{ "id": "uuid", "ts": "TIMESTAMP", "knd": { "trc_start": { "uid": "uuid|null", "attrs": "JSON" } } }
// "tid" is the trace id for the trace this span is a part of and "pid" is parent span id (if not root)
{ "id": "uuid", "ts": "TIMESTAMP", "knd": { "spn_open": { "tid": "uuid", "pid": "uuid|null", "lvl": "LEVEL", "attrs": "JSON" } } }
// "tid" is same as span and "sid" is parent span for this event (if it has one)
{ "id": "uuid", "ts": "TIMESTAMP", "knd": { "evt": { "tid": "uuid", "sid": "uuid|null", "lvl": "LEVEL", "attrs": "JSON" } } }
// for recording downstream trace ids and associated metadata.
// a "did" is recorded when a response from an external service has an `x-correlation-id` response header.
{ "id": "uuid", "ts": "TIMESTAMP", "knd": { "did": { "tid": "uuid", "sid": "uuid", "start": "TIMESTAMP", "attrs": "JSON" } } }
{ "id": "uuid", "ts": "TIMESTAMP", "knd": "spn_close" }
{ "id": "uuid", "ts": "TIMESTAMP", "knd": "trc_end" }
```

### `SQLite` Tables

- `traces` (`id` TEXT, `attrs` JSONB | NULL, `upstream_id` TEXT | NULL, `downstream_ids` JSONB ARRAY, `start` TEXT, `end` TEXT, `files` JSONB ARRAY)
  - insert on `trc_start`
  - update on `trc_end`
  - upsert on `did` (update `downstream_ids` for internal trace, and insert the downstream trace if not exists)
- `spans`  (`id` TEXT, `attrs` JSONB | NULL, `trace_id` TEXT, `parent_id` TEXT, `level` TEXT, `open` TEXT, `close` TEXT, `files` JSONB ARRAY)
  - insert on `spn_open`
  - update on `spn_close`
- `events` (`id` TEXT, `attrs` JSONB | NULL, `trace_id` TEXT, `span_id` TEXT, `level` TEXT, `timestamp` TEXT, `file` TEXT)
  - insert on `evt`

Long-term the intention is also to switch away from `tantivy` and just use `SQLite`'s FTS5 extension where
full-text search is needed.

## License

Copyright 2026 Ordinary Labs, LLC

Licensed under the GNU `AGPLv3`: <https://www.gnu.org/licenses/agpl-3.0.html>