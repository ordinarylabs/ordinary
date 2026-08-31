// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use super::ComponentRunStates;
use super::ordinary::host::extensions::{Code, Host, Metadata};

#[allow(clippy::unused_async_trait_impl)]
impl Host for ComponentRunStates {
    async fn raw_call(
        &mut self,
        _name: String,
        _operation: u16,
        _input: Vec<u8>,
    ) -> wasmtime::Result<Result<(Vec<u8>, Code, Metadata), String>> {
        Ok(Err("implement extension calls".into()))
    }
}
