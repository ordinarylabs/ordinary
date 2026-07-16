// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

// pub mod format;
mod layer;
pub mod logger;
mod visitor;
mod worker;
mod writer;

#[derive(Clone, Debug)]
pub enum StrString<'a> {
    Str(&'a str),
    String(String),
}

impl StrString<'_> {
    fn as_str(&self) -> &str {
        match self {
            Self::Str(s) => s,
            StrString::String(s) => s.as_str(),
        }
    }
}
