// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use super::ComponentRunStates;
use super::ordinary::host::extensions::{Code, Host, Metadata};
use crate::OrdinaryFunction;
use bytes::Bytes;
use wasmtime::bail;

#[allow(clippy::unused_async_trait_impl)]
impl Host for ComponentRunStates {
    async fn raw_call(
        &mut self,
        name: String,
        operation: u16,
        input: Vec<u8>,
    ) -> wasmtime::Result<Result<(Vec<u8>, Code, Metadata), String>> {
        let Some(ops) = self.allowed_extension_ops.get(&name) else {
            bail!("extension '{name}' is not allowed");
        };

        let Some((input_kind, output_kind)) = ops.get(&operation) else {
            bail!("operation with id '{operation}' is not allowed");
        };

        let Some(extension) = self.extensions.get(&name) else {
            bail!("extension '{name}' doesn't exist for this application");
        };

        let args = match OrdinaryFunction::normalize_from(
            &self.ffi,
            Bytes::copy_from_slice(input.as_slice()),
            input_kind,
        ) {
            Ok(c) => c,
            Err(err) => return Ok(Err(err.to_string())),
        };

        let (res, code, metadata) = match extension.call(operation, args).await {
            Ok(r) => r,
            Err(err) => {
                return Ok(Err(err.to_string()));
            }
        };

        let res = match OrdinaryFunction::format_to(&self.ffi, res, output_kind) {
            Ok(r) => r,
            Err(err) => return Ok(Err(err.to_string())),
        };

        let mut metadata_vec = Vec::with_capacity(metadata.len());
        for (k, v) in metadata {
            metadata_vec.push((k, v));
        }

        Ok(Ok((res.to_vec(), code, metadata_vec)))
    }
}
