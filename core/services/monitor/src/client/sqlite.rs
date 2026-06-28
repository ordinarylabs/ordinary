// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::client::OrdinaryMonitorClient;
use anyhow::bail;
use fs_err::File;
use rusqlite::Connection;
use rusqlite::types::ValueRef;
use serde::Deserialize;
use serde_json::{Number, Value};
use std::fmt::Write;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
struct ParsedOrdinaryEvent {
    id: String,
    ts: String,
    lvl: String,
    spn: Value,
    fld: Value,
}

#[must_use]
pub fn path(logs_dir: &Path) -> PathBuf {
    logs_dir.join("events.sqlite")
}

pub fn connect(logs_dir: &Path) -> anyhow::Result<Connection> {
    let path = path(logs_dir);

    let conn = Connection::open(&path)?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS events (
    id   TEXT PRIMARY KEY,
    ts   TEXT NOT NULL,
    lvl  TEXT NOT NULL,
    spn  BLOB,
    fld  BLOB,
    file TEXT NOT NULL
)",
        (),
    )?;

    Ok(conn)
}

#[allow(clippy::ref_option)]
pub fn index(
    client: &OrdinaryMonitorClient,
    conn: &Connection,
    name: &str,
    cursor: &Option<u64>,
    force: bool,
) -> anyhow::Result<()> {
    if cursor.is_some() && force {
        bail!("cannot set 'force' and 'cursor' at the same time");
    }

    let file_path = client.logs_dir.join("files").join(name);

    let file = File::open(&file_path)?;
    let mut reader = BufReader::new(file);

    if let Some(c) = cursor {
        reader.seek(SeekFrom::Start(*c))?;
    }

    let lines = reader.lines();
    let mut count = 0;

    if force {
        conn.execute("DELETE FROM events WHERE file = ?1", [name])?;
    }

    for line in lines {
        let line = line?;

        let ParsedOrdinaryEvent {
            id,
            ts,
            lvl,
            spn,
            fld,
        } = simd_json::from_slice::<ParsedOrdinaryEvent>(&mut line.into_bytes()[..])?;

        conn.execute(
            "INSERT INTO events (id, ts, lvl, spn, fld, file) VALUES (?1, ?2, ?3, jsonb(?4), jsonb(?5), ?6)",
            (&id, &ts, &lvl, &simd_json::to_string(&spn)?, &simd_json::to_string(&fld)?, name),
        )?;
        count += 1;
    }

    tracing::info!(file = %name, lines = count, "indexed");

    Ok(())
}

pub fn query(client: &OrdinaryMonitorClient, query: &str) -> anyhow::Result<String> {
    let conn = connect(&client.logs_dir)?;

    let mut stmt = conn.prepare(query)?;
    let cols = stmt
        .column_names()
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>();

    tracing::warn!(?cols);

    let row_iter = stmt.query_map([], |row| {
        let mut map: serde_json::Map<String, Value> = serde_json::Map::new();

        for (i, col) in cols.iter().enumerate() {
            let val = row.get_ref(i).expect("valid ref");

            match val {
                ValueRef::Null => map.insert(col.clone(), Value::Null),
                ValueRef::Text(val) => map.insert(
                    col.clone(),
                    Value::String(
                        str::from_utf8(val)
                            .expect("failed to convert to utf8")
                            .to_string(),
                    ),
                ),
                ValueRef::Integer(num) => map.insert(col.clone(), Value::Number(Number::from(num))),
                ValueRef::Real(real) => map.insert(
                    col.clone(),
                    Value::Number(Number::from_f64(real).expect("failed to convert f64")),
                ),
                ValueRef::Blob(bytes) => map.insert(
                    col.clone(),
                    Value::Array(
                        bytes
                            .iter()
                            .map(|b| Value::Number(Number::from(*b)))
                            .collect::<Vec<_>>(),
                    ),
                ),
            };
        }

        Ok(Value::Object(map))
    })?;

    let mut jsonl = String::new();

    for row in row_iter {
        let row = row?;

        let line = simd_json::to_string(&row)?;
        writeln!(&mut jsonl, "{line}")?;
    }

    Ok(jsonl)
}
