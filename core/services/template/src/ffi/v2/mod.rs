// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::{OrdinaryTemplate, TemplateResult};
use bytes::Bytes;
use http::StatusCode;
use ordinary_types::Field;
use wasmtime::{
    Store,
    component::{Linker, ResourceTable},
};
use wasmtime_wasi::p2::add_to_linker_async;
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

use wasmtime::component::bindgen;

bindgen!({
    path: "./src/ffi/v2/template.wit",
    world: "template",
    exports: { default: async },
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

pub async fn call(
    template: &OrdinaryTemplate,
    args: Bytes,
    additional_fields: Option<Vec<Field>>,
) -> anyhow::Result<TemplateResult> {
    let args = template.serialize_fields(args, additional_fields)?;

    let mut linker = Linker::new(&template.engine);
    add_to_linker_async(&mut linker)?;

    let wasi = WasiCtx::builder().build();
    let state = ComponentRunStates {
        wasi_ctx: wasi,
        resource_table: ResourceTable::new(),
    };
    let mut store = Store::new(&template.engine, state);

    let lock = template.component.read().await;

    let Some(component) = &*lock else {
        return Ok(TemplateResult::StatusCode(StatusCode::SERVICE_UNAVAILABLE));
    };

    let template = Template::instantiate_async(&mut store, component, &linker).await?;
    let result = template.interface0.call_run(&mut store, &args).await?;

    match result {
        Ok(res) => Ok(TemplateResult::Result(Bytes::copy_from_slice(
            res.as_slice(),
        ))),
        Err(err) => {
            tracing::error!(%err);
            Ok(TemplateResult::StatusCode(
                StatusCode::INTERNAL_SERVER_ERROR,
            ))
        }
    }
}
