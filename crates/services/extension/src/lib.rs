#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::missing_errors_doc, clippy::cast_sign_loss)]

// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

pub mod runtime;

use bytes::Bytes;
use hashbrown::HashMap;
use ordinary_types::Kind;
use rustc_hash::FxHashMap;
use std::sync::Arc;
use tracing::instrument;
use wasmtime::component::Component;
use wasmtime::{Engine, Store};

type ExtensionV1 = Arc<
    tokio::sync::Mutex<
        Option<(
            Store<runtime::v1::ComponentRunStates>,
            runtime::v1::Extension,
        )>,
    >,
>;

struct ExtensionOp {
    idx: u16,
    input: Kind,
    output: Kind,
}

pub struct OrdinaryExtension {
    // todo: consider nohash-hasher
    operations: FxHashMap<u16, ExtensionOp>,
    operations_string_map: HashMap<String, ExtensionOp>,

    engine: Engine,
    extension_v1: ExtensionV1,
}

#[allow(clippy::unused_async_trait_impl)]
impl OrdinaryExtension {
    #[allow(clippy::unused_async)]
    pub async fn new(src: Option<Bytes>, engine: Engine) -> anyhow::Result<Self> {
        let operations = FxHashMap::default();
        let operations_string_map = HashMap::new();

        let extension_v1 = if let Some(src) = src {
            let component = Component::from_binary(&engine, src.as_ref())?;

            let (store, host) = runtime::v1::instantiate(&engine, &component).await?;

            Arc::new(tokio::sync::Mutex::new(Some((store, host))))
        } else {
            Arc::new(tokio::sync::Mutex::new(None))
        };

        Ok(OrdinaryExtension {
            operations,
            operations_string_map,
            engine,
            extension_v1,
        })
    }

    #[instrument(skip_all, err)]
    pub async fn set(&self, src: &[u8]) -> anyhow::Result<()> {
        let component = Component::new(&self.engine, src)?;
        let (store, extension) = runtime::v1::instantiate(&self.engine, &component).await?;

        {
            let mut lock = self.extension_v1.lock().await;
            *lock = Some((store, extension));
        }

        Ok(())
    }

    #[must_use]
    pub fn operation_io(&self, op: u16) -> Option<(Kind, Kind)> {
        self.operations
            .get(&op)
            .map(|op| (op.input.clone(), op.output.clone()))
    }

    #[must_use]
    pub fn operation_io_by_name(&self, op: &String) -> Option<(Kind, Kind)> {
        self.operations_string_map
            .get(op)
            .map(|op| (op.input.clone(), op.output.clone()))
    }

    #[must_use]
    pub fn operation_id_by_name(&self, op: &String) -> Option<u16> {
        self.operations_string_map.get(op).map(|op| op.idx)
    }

    #[allow(clippy::unused_async)]
    pub async fn call(
        &self,
        op: u16,
        args: Bytes,
    ) -> anyhow::Result<(Bytes, u16, HashMap<String, String>)> {
        runtime::v1::call(self, op, args).await
    }
}
