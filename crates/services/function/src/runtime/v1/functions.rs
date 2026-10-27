// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use super::ComponentRunStates;
use super::ordinary::host::functions::{Body, Code, Ctx, Host, Metadata, RenderMode};
use wasmtime::component::Resource;

#[expect(clippy::unused_async_trait_impl)]
impl Host for ComponentRunStates {
    async fn raw_call(
        &mut self,
        _name: String,
        _ctx: Resource<Ctx>,
        _input: Vec<u8>,
        _claims: Option<Vec<u8>>,
    ) -> wasmtime::Result<Result<(Vec<u8>, Code, Metadata), String>> {
        Ok(Err("implement cross-fn calling".into()))
    }

    async fn raw_render(
        &mut self,
        _name: String,
        _ctx: Resource<Ctx>,
        _params: Vec<u8>,
        _mode: RenderMode,
    ) -> wasmtime::Result<Result<(Body, Code, Metadata), String>> {
        Ok(Err("implement cross-fn rendering".into()))
    }
}
