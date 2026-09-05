// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use super::ComponentRunStates;
use super::ordinary::extension::events::{Host, HostSpan, Level};
use ordinary_server_utils::{LatencyDisplay, host_args_to_event, host_args_to_span};
use std::time::Instant;
use wasmtime::component::{Resource, ResourceTableError};

pub struct WrappedSpan {
    start: Option<Instant>,
    span: tracing::Span,
}

impl Level {
    fn as_util_level(self) -> ordinary_server_utils::Level {
        match self {
            Level::Trace => ordinary_server_utils::Level::Trace,
            Level::Debug => ordinary_server_utils::Level::Debug,
            Level::Info => ordinary_server_utils::Level::Info,
            Level::Warn => ordinary_server_utils::Level::Warn,
            Level::Error => ordinary_server_utils::Level::Error,
        }
    }
}

#[allow(clippy::unused_async_trait_impl)]
impl Host for ComponentRunStates {
    async fn event(
        &mut self,
        level: Level,
        message: String,
        fields: Vec<(String, String)>,
    ) -> wasmtime::Result<()> {
        host_args_to_event(&level.as_util_level(), &message, fields);
        Ok(())
    }
}

#[allow(clippy::unused_async_trait_impl)]
impl HostSpan for ComponentRunStates {
    async fn new(
        &mut self,
        level: Level,
        name: String,
        fields: Vec<(String, String)>,
    ) -> wasmtime::Result<Resource<WrappedSpan>> {
        Ok(self.resource_table.push(WrappedSpan {
            start: Some(Instant::now()),
            span: host_args_to_span(&level.as_util_level(), &name, fields),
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
                .in_scope(|| host_args_to_span(&level.as_util_level(), &name, fields)),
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
            host_args_to_event(&level.as_util_level(), &message, fields);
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
