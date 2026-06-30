// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::{OrdinaryTemplate, TemplateResult};

use ordinary_utils::wasm::{read_mem_wasip1, write_mem_wasip1};

use anyhow::bail;
use bytes::{Bytes, BytesMut};
use http::StatusCode;
use ordinary_config::TemplateFfiSerialization;
use parking_lot::Mutex;
use std::sync::Arc;
use wasi_common::{
    WasiCtx,
    sync::{WasiCtxBuilder, add_to_linker},
};
use wasmtime::{Caller, Linker, Memory, MemoryType, Store};

pub fn call(template: &OrdinaryTemplate, args: &Bytes) -> anyhow::Result<TemplateResult> {
    let mut linker = Linker::new(&template.engine);
    add_to_linker(&mut linker, |s| s)?;

    let wasi = WasiCtxBuilder::new().build();
    let mut store = Store::new(&template.engine, wasi);

    let memory_ty = MemoryType::new(1, None);
    Memory::new(&mut store, memory_ty)?;

    let args = match template.config.ffi.serialization {
        TemplateFfiSerialization::FlexBufferVector => args.clone(),
        TemplateFfiSerialization::Json => {
            tracing::error!(err = %"Json serialization format is not supported for V1 FFI");
            return Ok(TemplateResult::StatusCode(
                StatusCode::INTERNAL_SERVER_ERROR,
            ));
        }
    };

    linker.func_wrap(
        "env",
        "host_get_input",
        move |mut caller: Caller<'_, WasiCtx>| -> i64 {
            if let Some(res) = write_mem_wasip1(&mut caller, args.as_ref()) {
                return res;
            }

            0
        },
    )?;

    let out = Arc::new(Mutex::new(Bytes::new()));
    let out_clone = Arc::clone(&out);

    linker.func_wrap(
        "env",
        "host_set_output",
        move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i32 {
            // todo: evaluate whether `zeroed` or `resize` is faster
            let mut buf = BytesMut::zeroed(len as usize);

            if read_mem_wasip1(&mut caller, ptr, &mut buf).is_ok() {
                let mut out = out_clone.lock();
                *out = buf.into();

                drop(out);

                return 1;
            }

            0
        },
    )?;

    let lock = template.module.read();

    if let Some(module) = &*lock {
        linker.module(&mut store, "", module)?;
    } else {
        return Ok(TemplateResult::StatusCode(StatusCode::SERVICE_UNAVAILABLE));
    }

    if linker
        .get_default(&mut store, "")?
        .typed::<(), ()>(&store)?
        .call(&mut store, ())
        .is_err()
    {
        bail!("wasm call failed");
    }

    let out = out.lock();
    Ok(TemplateResult::Result(out.clone()))
}
