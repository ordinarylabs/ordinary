// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::{OrdinaryTemplate, TemplateResult};
use bytes::Bytes;
use http::StatusCode;
use std::time::Instant;
#[cfg(tracing_unstable)]
use valuable::{Mappable, Valuable, Value, Visit};
use wasmtime::{
    Engine, Store,
    component::{Linker, ResourceTable},
};
use wasmtime_wasi::p2::add_to_linker_async;
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

use crate::ffi::v2::ordinary::host::events::{Host, HostSpan, Level};
use ordinary_utils::LatencyDisplay;
#[cfg(tracing_unstable)]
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

#[cfg(not(tracing_unstable))]
impl std::fmt::Display for GuestFields {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use std::fmt::Write;

        f.write_char('{')?;

        let len = self.0.len();
        let last_i = if len > 0 { len - 1 } else { 0 };

        for (i, (k, v)) in self.0.iter().enumerate() {
            write!(f, "\"{k}\":\"{v}\"")?;

            if i < last_i {
                f.write_char(',')?;
            }
        }

        f.write_char('}')
    }
}

#[cfg(tracing_unstable)]
impl Mappable for GuestFields {
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.0.len(), Some(self.0.len()))
    }
}

#[cfg(tracing_unstable)]
impl Valuable for GuestFields {
    fn as_value(&self) -> Value<'_> {
        Value::Mappable(self)
    }

    fn visit(&self, visit: &mut dyn Visit) {
        for (name, value) in &self.0 {
            let mut value_bytes = value.as_bytes().to_vec();

            if let Ok(parsed) = simd_json::from_slice::<serde_json::Value>(&mut value_bytes) {
                visit.visit_entry(name.as_value(), JsonValuable(parsed).as_value());
            } else {
                visit.visit_entry(name.as_value(), value.as_value());
            }
        }
    }
}

fn host_args_to_span(level: Level, name: &str, fields: Vec<(String, String)>) -> tracing::Span {
    if fields.is_empty() {
        match level {
            Level::Trace => tracing::trace_span!("_n", _n = name),
            Level::Debug => tracing::debug_span!("_n", _n = name),
            Level::Info => tracing::info_span!("_n", _n = name),
            Level::Warn => tracing::warn_span!("_n", _n = name),
            Level::Error => tracing::error_span!("_n", _n = name),
        }
    } else {
        #[cfg(tracing_unstable)]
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
        #[cfg(not(tracing_unstable))]
        match level {
            Level::Trace => {
                tracing::trace_span!("_n", _n = name, _f = display(&GuestFields(fields)))
            }
            Level::Debug => {
                tracing::debug_span!("_n", _n = name, _f = display(&GuestFields(fields)))
            }
            Level::Info => {
                tracing::info_span!("_n", _n = name, _f = display(&GuestFields(fields)))
            }
            Level::Warn => {
                tracing::warn_span!("_n", _n = name, _f = display(&GuestFields(fields)))
            }
            Level::Error => {
                tracing::error_span!("_n", _n = name, _f = display(&GuestFields(fields)))
            }
        }
    }
}

fn host_args_to_event(level: Level, message: &str, fields: Vec<(String, String)>) {
    if fields.is_empty() {
        match level {
            Level::Trace => tracing::trace!("{message}"),
            Level::Debug => tracing::debug!("{message}"),
            Level::Info => tracing::info!("{message}"),
            Level::Warn => tracing::warn!("{message}"),
            Level::Error => tracing::error!("{message}"),
        }
    } else {
        #[cfg(tracing_unstable)]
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

        #[cfg(not(tracing_unstable))]
        match level {
            Level::Trace => tracing::trace!(_f = display(&GuestFields(fields)), "{message}"),
            Level::Debug => tracing::debug!(_f = display(&GuestFields(fields)), "{message}"),
            Level::Info => tracing::info!(_f = display(&GuestFields(fields)), "{message}"),
            Level::Warn => tracing::warn!(_f = display(&GuestFields(fields)), "{message}"),
            Level::Error => tracing::error!(_f = display(&GuestFields(fields)), "{message}"),
        }
    }
}

impl Host for ComponentRunStates {
    async fn event(
        &mut self,
        level: Level,
        message: String,
        fields: Vec<(String, String)>,
    ) -> wasmtime::Result<()> {
        host_args_to_event(level, &message, fields);
        Ok(())
    }
}

impl HostSpan for ComponentRunStates {
    async fn new(
        &mut self,
        level: Level,
        name: String,
        fields: Vec<(String, String)>,
    ) -> wasmtime::Result<Resource<WrappedSpan>> {
        Ok(self.resource_table.push(WrappedSpan {
            start: Some(Instant::now()),
            span: host_args_to_span(level, &name, fields),
        })?)
    }

    async fn nest(
        &mut self,
        rep: Resource<WrappedSpan>,
        level: Level,
        name: String,
        fields: Vec<(String, String)>,
    ) -> wasmtime::Result<Resource<WrappedSpan>> {
        let curr_span = self.resource_table.get(&rep)?;
        Ok(self.resource_table.push(WrappedSpan {
            start: Some(Instant::now()),
            span: curr_span
                .span
                .in_scope(|| host_args_to_span(level, &name, fields)),
        })?)
    }

    async fn event(
        &mut self,
        rep: Resource<WrappedSpan>,
        level: Level,
        message: String,
        fields: Vec<(String, String)>,
    ) -> wasmtime::Result<()> {
        let curr_span = self.resource_table.get(&rep)?;

        curr_span.span.in_scope(|| {
            host_args_to_event(level, &message, fields);
        });

        Ok(())
    }

    #[allow(clippy::cast_precision_loss)]
    async fn close(&mut self, rep: Resource<WrappedSpan>) -> wasmtime::Result<()> {
        {
            let curr_span = self.resource_table.get(&rep)?;
            if let Some(start) = curr_span.start {
                let time = start.elapsed();

                curr_span.span.in_scope(|| {
                    tracing::info!(time = %LatencyDisplay(time.as_nanos() as f64), "close");
                });
            }
        }

        let _ = self.resource_table.delete(rep)?;

        Ok(())
    }

    #[allow(clippy::cast_precision_loss)]
    async fn drop(&mut self, rep: Resource<WrappedSpan>) -> wasmtime::Result<()> {
        let mut should_delete = false;
        {
            let res = self.resource_table.get(&rep);

            match res {
                Ok(curr_span) => {
                    should_delete = true;

                    if let Some(start) = curr_span.start {
                        let time = start.elapsed();

                        curr_span.span.in_scope(|| {
                            tracing::info!(time = %LatencyDisplay(time.as_nanos() as f64), "drop");
                        });
                    }
                }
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

pub async fn call(template: &OrdinaryTemplate, args: Bytes) -> anyhow::Result<TemplateResult> {
    let args = template.serialize_fields(args)?;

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
