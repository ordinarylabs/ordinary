// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

pub mod events;

use crate::OrdinaryExtension;
use bytes::Bytes;
pub use events::WrappedSpan;
use hashbrown::HashMap;
use http::StatusCode;
use wasmtime::component::{Component, HasSelf, Linker, ResourceTable, bindgen};
use wasmtime::{Engine, Store};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

bindgen!({
    path: "./src/runtime/v1/extension.wit",
    world: "extension",
    exports: { default: async },
    imports: { default: async | trappable },
    with: {
        "ordinary:extension/events.span": WrappedSpan,
    },
});

pub struct ComponentRunStates {
    pub wasi_ctx: WasiCtx,
    pub resource_table: ResourceTable,
}

impl WasiView for ComponentRunStates {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi_ctx,
            table: &mut self.resource_table,
        }
    }
}

impl ordinary::extension::types::Host for ComponentRunStates {}

#[allow(clippy::unused_async)]
pub async fn call(
    ext: &OrdinaryExtension,
    op: u16,
    args: Bytes,
) -> anyhow::Result<(Bytes, u16, HashMap<String, String>)> {
    let mut lock = ext.extension_v1.lock().await;

    let Some((store, host)) = lock.as_mut() else {
        return Ok((
            Bytes::new(),
            StatusCode::SERVICE_UNAVAILABLE.as_u16(),
            HashMap::new(),
        ));
    };

    let result = host
        .interface0
        .call_raw_call(store, op, args.as_ref())
        .await?;

    match result {
        Ok((res, code, metadata)) => {
            let mut map = HashMap::new();

            for (k, v) in metadata {
                map.insert(k, v);
            }

            Ok((Bytes::copy_from_slice(res.as_slice()), code, map))
        }
        Err(err) => {
            tracing::error!(%err);
            Ok((
                Bytes::new(),
                StatusCode::INTERNAL_SERVER_ERROR.as_u16(),
                HashMap::new(),
            ))
        }
    }
}

pub async fn instantiate(
    engine: &Engine,
    component: &Component,
) -> anyhow::Result<(Store<ComponentRunStates>, Extension)> {
    let mut linker = Linker::new(engine);

    Extension::add_to_linker::<_, HasSelf<_>>(&mut linker, |s| s)?;
    wasmtime_wasi::p2::add_to_linker_async(&mut linker)?;

    let wasi = WasiCtx::builder().build();

    let state = ComponentRunStates {
        wasi_ctx: wasi,
        resource_table: ResourceTable::new(),
    };
    let mut store = Store::new(engine, state);

    let host = Extension::instantiate_async(&mut store, component, &linker).await?;

    Ok((store, host))
}
