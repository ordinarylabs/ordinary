// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::{OrdinaryTemplate, TemplateResult};
use bytes::Bytes;
use http::StatusCode;
use ordinary_types::Field;
use std::time::Instant;
use valuable::{Mappable, Valuable, Value, Visit};
use wasmtime::{
    Engine, Store,
    component::{Linker, ResourceTable},
};
use wasmtime_wasi::p2::add_to_linker_async;
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

use crate::ffi::v2::ordinary::host::events::{Host, HostSpan, Level};
use ordinary_utils::LatencyDisplay;
use ordinary_utils::json::JsonValuable;
use wasmtime::component::{Component, HasSelf, Resource, ResourceTableError, bindgen};

bindgen!({
    path: "./src/ffi/v2/host.wit",
    world: "host",
    exports: { default: async },
    imports: { default: async | trappable },
    with: {
        "ordinary:host/events.span": WrappedSpan
    },
});

pub struct WrappedSpan {
    start: Option<Instant>,
    span: tracing::Span,
}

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

struct GuestFields(pub Vec<(String, String)>);

#[cfg(tracing_unstable)]
impl Mappable for GuestFields {
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.0.len(), Some(self.0.len()))
    }
}

impl Valuable for GuestFields {
    fn as_value(&self) -> Value<'_> {
        Value::Mappable(self)
    }

    fn visit(&self, visit: &mut dyn Visit) {
        for (name, value) in &self.0 {
            let mut value = value.as_bytes().to_vec();

            if let Ok(parsed) = simd_json::from_slice::<serde_json::Value>(&mut value) {
                visit.visit_entry(name.as_value(), JsonValuable(parsed).as_value());
            }
        }
    }
}

fn host_args_to_span(
    level: Level,
    name: &str,
    fields: Option<Vec<(String, String)>>,
) -> tracing::Span {
    if let Some(fields) = fields {
        match level {
            Level::Trace => {
                tracing::trace_span!(
                    "_n",
                    _n = name,
                    _f = tracing::field::valuable(&GuestFields(fields))
                )
            }
            Level::Debug => {
                tracing::debug_span!(
                    "_n",
                    _n = name,
                    _f = tracing::field::valuable(&GuestFields(fields))
                )
            }
            Level::Info => {
                tracing::info_span!(
                    "_n",
                    _n = name,
                    _f = tracing::field::valuable(&GuestFields(fields))
                )
            }
            Level::Warn => {
                tracing::warn_span!(
                    "_n",
                    _n = name,
                    _f = tracing::field::valuable(&GuestFields(fields))
                )
            }
            Level::Error => {
                tracing::error_span!(
                    "_n",
                    _n = name,
                    _f = tracing::field::valuable(&GuestFields(fields))
                )
            }
        }
    } else {
        match level {
            Level::Trace => tracing::trace_span!("_n", _n = name),
            Level::Debug => tracing::debug_span!("_n", _n = name),
            Level::Info => tracing::info_span!("_n", _n = name),
            Level::Warn => tracing::warn_span!("_n", _n = name),
            Level::Error => tracing::error_span!("_n", _n = name),
        }
    }
}

fn host_args_to_event(level: Level, message: Option<&str>, fields: Option<Vec<(String, String)>>) {
    if let Some(message) = &message {
        if let Some(fields) = fields {
            match level {
                Level::Trace => tracing::trace!(
                    _f = tracing::field::valuable(&GuestFields(fields)),
                    "{message}"
                ),
                Level::Debug => tracing::debug!(
                    _f = tracing::field::valuable(&GuestFields(fields)),
                    "{message}"
                ),
                Level::Info => tracing::info!(
                    _f = tracing::field::valuable(&GuestFields(fields)),
                    "{message}"
                ),
                Level::Warn => tracing::warn!(
                    _f = tracing::field::valuable(&GuestFields(fields)),
                    "{message}"
                ),
                Level::Error => tracing::error!(
                    _f = tracing::field::valuable(&GuestFields(fields)),
                    "{message}"
                ),
            }
        } else {
            match level {
                Level::Trace => tracing::trace!("{message}"),
                Level::Debug => tracing::debug!("{message}"),
                Level::Info => tracing::info!("{message}"),
                Level::Warn => tracing::warn!("{message}"),
                Level::Error => tracing::error!("{message}"),
            }
        }
    } else if let Some(fields) = fields {
        match level {
            Level::Trace => tracing::trace!(_f = tracing::field::valuable(&GuestFields(fields))),
            Level::Debug => tracing::debug!(_f = tracing::field::valuable(&GuestFields(fields))),
            Level::Info => tracing::info!(_f = tracing::field::valuable(&GuestFields(fields))),
            Level::Warn => tracing::warn!(_f = tracing::field::valuable(&GuestFields(fields))),
            Level::Error => tracing::error!(_f = tracing::field::valuable(&GuestFields(fields))),
        }
    }
}

impl Host for ComponentRunStates {
    async fn event(
        &mut self,
        level: Level,
        message: Option<String>,
        fields: Option<Vec<(String, String)>>,
    ) -> wasmtime::Result<()> {
        if message.is_none() && fields.is_none() {
            wasmtime::bail!("'message' or 'fields' must be set");
        }

        host_args_to_event(level, message.as_deref(), fields);

        Ok(())
    }
}

impl HostSpan for ComponentRunStates {
    async fn new(
        &mut self,
        level: Level,
        name: String,
        with_timing: bool,
        fields: Option<Vec<(String, String)>>,
    ) -> wasmtime::Result<Resource<WrappedSpan>> {
        Ok(self.resource_table.push(WrappedSpan {
            start: with_timing.then_some(Instant::now()),
            span: host_args_to_span(level, &name, fields),
        })?)
    }

    async fn nest(
        &mut self,
        rep: Resource<WrappedSpan>,
        level: Level,
        name: String,
        with_timing: bool,
        fields: Option<Vec<(String, String)>>,
    ) -> wasmtime::Result<Resource<WrappedSpan>> {
        let curr_span = self.resource_table.get(&rep)?;
        Ok(self.resource_table.push(WrappedSpan {
            start: with_timing.then_some(Instant::now()),
            span: curr_span
                .span
                .in_scope(|| host_args_to_span(level, &name, fields)),
        })?)
    }

    async fn event(
        &mut self,
        rep: Resource<WrappedSpan>,
        level: Level,
        message: Option<String>,
        fields: Option<Vec<(String, String)>>,
    ) -> wasmtime::Result<()> {
        if message.is_none() && fields.is_none() {
            wasmtime::bail!("'message' or 'fields' must be set");
        }

        let curr_span = self.resource_table.get(&rep)?;

        curr_span.span.in_scope(|| {
            host_args_to_event(level, message.as_deref(), fields);
        });

        Ok(())
    }

    #[allow(clippy::cast_precision_loss)]
    async fn close(&mut self, rep: Resource<WrappedSpan>) -> wasmtime::Result<()> {
        {
            let curr_span = self.resource_table.get(&rep)?;
            if let Some(start) = curr_span.start {
                let time = start.elapsed();
                tracing::info!(time = %LatencyDisplay(time.as_nanos() as f64), "close");
            }
        }

        let _ = self.resource_table.delete(rep)?;

        Ok(())
    }

    async fn drop(&mut self, rep: Resource<WrappedSpan>) -> wasmtime::Result<()> {
        let mut should_delete = false;
        {
            let res = self.resource_table.get(&rep);

            match res {
                Ok(_) => should_delete = true,
                Err(ResourceTableError::NotPresent) => (),
                Err(err) => wasmtime::bail!(err),
            }
        }

        if should_delete {
            let _ = self.resource_table.delete(rep)?;
        }

        Ok(())
    }
}

pub async fn call(
    template: &OrdinaryTemplate,
    args: Bytes,
    additional_fields: Option<Vec<Field>>,
) -> anyhow::Result<TemplateResult> {
    let args = template.serialize_fields(args, additional_fields)?;

    let mut lock = template.host_v2.lock().await;

    {
        let Some((store, host)) = lock.as_mut() else {
            return Ok(TemplateResult::StatusCode(StatusCode::SERVICE_UNAVAILABLE));
        };

        let result = host.interface0.call_run(store, &args).await?;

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
}

pub async fn instantiate(
    engine: &Engine,
    component: &Component,
) -> anyhow::Result<(Store<ComponentRunStates>, Host_)> {
    let mut linker = Linker::new(engine);

    Host_::add_to_linker::<_, HasSelf<_>>(&mut linker, |s| s)?;
    add_to_linker_async(&mut linker)?;

    let wasi = WasiCtx::builder().build();
    let state = ComponentRunStates {
        wasi_ctx: wasi,
        resource_table: ResourceTable::new(),
    };
    let mut store = Store::new(engine, state);

    let host = Host_::instantiate_async(&mut store, component, &linker).await?;

    Ok((store, host))
}
