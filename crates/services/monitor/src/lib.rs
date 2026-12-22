#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![expect(clippy::missing_errors_doc)]

// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use serde::{Deserialize, Serialize};
use time::format_description::BorrowedFormatItem;
use time::macros::format_description;
use utoipa::ToSchema;

pub static LOG_FILE_FORMAT: &[BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:6]Z");

#[cfg(feature = "client")]
pub mod client;

#[cfg(feature = "service")]
pub mod service;

#[cfg(feature = "service")]
pub mod tracing;

#[derive(Deserialize, ToSchema)]
pub struct LogSpan {
    pub name: String,

    // env: Option<String>,
    // id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub host: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub sni: Option<String>,
    // ip: Option<String>,
    // path: Option<String>,
    // query: Option<String>,

    // i: Option<u8>,
    // nm: Option<String>,

    // trigger: Option<String>,

    // flavor: Option<String>,
}

// #[derive(Deserialize)]
// struct LogFields {
// message: Option<String>,

// headers: Option<String>,

// version: Option<String>,
// method: Option<String>,

// status: Option<u16>,

// token: Option<String>,

// ts: Option<String>,
// path: Option<String>,
// query: Option<String>,
// correlation: Option<String>,
// flags: Option<String>,
// }

#[derive(Deserialize, ToSchema)]
pub struct LogLine {
    // timestamp: String,
    // level: String,
    // fields: LogFields,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub spans: Option<Vec<LogSpan>>,
}

#[derive(Serialize, Deserialize, ToSchema, Clone, Debug)]
pub struct LogFileMetadata {
    pub name: String,
    /// the actual size of file on disk (even if compressed)
    pub size: u64,
}
