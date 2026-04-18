<!--
Copyright (C) 2026 Ordinary Labs, LLC.

SPDX-License-Identifier: AGPL-3.0-only
-->

# Architecture

This is the architecture diagram for the `ordinary-monitor` service.

## Flow

The Ordinary API and Applications write to the log files using [
`tracing_appender`](https://crates.io/crates/tracing-appender).

The `ordinary-monitor` service periodically reads from the log files JSON-formatted log lines are written to via
`tracing_appender` and then sorts them into compressed archive files for each of the domains. The rate at which the
compressed sync operation happens and the size or time duration for the archived files are both configurable.

i.e. sync on a random interval between 15 and 30sec, to archive files which each store at most 30min OR 15mb (whichever
comes first) worth of log lines.

In the above scenario in 30min blocks--or until 10mb in log lines have been written to the current archive file--
every 15-30 seconds the archive file will be decompressed, appended to and recompressed.

### Server Log Management

```mermaid
flowchart LR
    style client fill:limegreen,stroke:black,color:black;
    style monitor fill:purple,stroke:black,color:black;
    style api fill:blue,stroke:black,color:black;
    style app fill:blue,stroke:black,color:black;
    style logs fill:red,stroke:black,color:black;
    style archive fill:yellow,stroke:black,color:black;
    client(Ordinary Studio & CLI)
    api(Ordinary API)
    app("Ordinary App(s)")
    monitor(Ordinary Monitor Service)
    logs(Log Files)
    archive(Compressed Archive)
    client -. request .-> api
    app -- write --> logs
    api -- write --> logs
    logs -- get --> monitor
    monitor -- write --> archive
    archive == get ==> monitor
    monitor == archive ==> api
    api == archive ==> client
    api -. request .-> monitor
```

On the client side, log archives are requested by time range and then indexed into a [
`tantivy`](https://crates.io/crates/tantivy) store for more efficient querying, as well as being stored on the local
file system as compressed JSON-formatted log lines.

Continuing with the example configuration from the server: if the client is configured to poll logs every
5min it will also maintain a cursor into file it most recently requested as it can receive the same file back
for up to 30min at a time and does not want to duplicate records in the `tantivy` index or the local archive.

The local client archive can be managed with settings and is mostly useful as a backup if `tantivy` needs to be
re-indexed for any reason. It can also be useful for those who would like to work directly with the raw JSON-formatted
log lines.

### Client Log Management

```mermaid
flowchart LR
    style client fill:limegreen,stroke:black,color:black;
    style monitor fill:purple,stroke:black,color:black;
    style api fill:blue,stroke:black,color:black;
    style index fill:orange,stroke:black,color:black;
    style archive fill:yellow,stroke:black,color:black;
    client(Ordinary Studio & CLI)
    api(Ordinary API)
    monitor(Ordinary Monitor Client)
    archive(Compressed Archive)
    index(Search Index)
    client -. request .-> monitor
    monitor -. request .-> api
    api -- archive --> monitor
    monitor -- index --> index
    monitor -- write --> archive
    monitor -. query .-> index
    index == result ==> monitor
    monitor == result ==> client
```

## Responsibility

Both the `ordinary-monitor` service and client are responsible for maintaining the log state for the Ordinary Server,
and Ordinary clients (Studio & CLI), respectively.

### Monitor Service

The server/service is responsible for correctly sorting/archiving log lines which have been appended by the `tracing_appender`.

### Monitor Client

The client is responsible for only asking for log archives it is not likely to have seen in their entirety as well
as maintaining cursors and indexes for archives they have seen.

## Operation Sequence

```mermaid
sequenceDiagram
    autonumber
    box Black Client
    participant app as Ordinary Studio/CLI
    participant client as Ordinary Monitor Client
    participant index as Search Index
    participant cfs as File System
    end
    box Indigo Server
    participant api as Ordinary API
    participant service as Ordinary Monitor Client
    participant sfs as File System
    end
    app -->> client: query
    client -->> cfs: File::read()
    cfs -->> client: last timestamp
    client -->> client: evaluate need for server refetch
    alt needs refetch
    client ->> api: GET /v1/app/logs/metadata
    api -->> service: list_archive()
    service -->> sfs: read_dir()
    sfs -->> service: archive entries
    service -->> api: archive entry metadata
    api ->> client: archives metadata
    client -->> cfs: File::read()
    cfs -->> client: file/line cursor
    client ->> api: GET /v1/app/logs/files/{file}?range=0,10
    api -->> service: get_file()
    service -->> sfs: File::read()
    sfs -->> service: compressed file
    alt range on request
    service -->> service: decompress
    service -->> service: select lines
    service -->> service: recompress
    end
    service -->> api: compressed file
    api ->> client: compressed file
    client -->> cfs: sync with local archive
    client -->> index: index
    end
    client -->> index: query
    index -->> client: results
    client -->> app: results
```
