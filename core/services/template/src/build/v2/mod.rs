// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

mod bindgen;
mod compile;

pub use bindgen::{BINDGEN_CARGO_TOML, HOST_WIT, bindgen};
pub use compile::compile;
