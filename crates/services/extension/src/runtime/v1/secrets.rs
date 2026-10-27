// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use super::ComponentRunStates;
use super::ordinary::host::secrets::Host;

#[expect(clippy::unused_async_trait_impl)]
impl Host for ComponentRunStates {
    async fn get(&mut self, name: String) -> wasmtime::Result<Option<String>> {
        if self.allowed_secrets.contains(&name) {
            // todo: implement host secret retrieval
        }

        Ok(None)
    }
}
