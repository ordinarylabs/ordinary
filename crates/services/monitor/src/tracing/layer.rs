// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::tracing::StrString;
use crate::tracing::visitor::{DomainVisitor, HostVisitor, JsonVisitor, SniVisitor};
pub(crate) use crate::tracing::worker::{Msg, OrdinaryWorker, OrdinaryWorkerGuard, Route};
use bytes::{BufMut, Bytes};
use crossbeam_channel::Sender;
use serde::Serializer;
use serde::ser::SerializeMap;
use smallvec::SmallVec;
use std::cell::RefCell;
use std::path::Path;
use time::UtcDateTime;
use time::format_description::BorrowedFormatItem;
use tracing_core::span::{Attributes, Id, Record};
use tracing_core::{Event, Subscriber};
use tracing_serde::{AsSerde, SerializeLevel};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;
use tracing_subscriber::registry::{ExtensionsMut, LookupSpan};
use uuid::{ContextV7, Uuid, timestamp};

pub struct OrdinaryLayer {
    sender: Sender<Msg>,
    date_format: &'static [BorrowedFormatItem<'static>],
}

impl OrdinaryLayer {
    pub fn new(
        stdio: bool,
        stored: bool,
        logs_dir: &Path,
        ttl_hours: u16,
        rotation_mins: u16,
        rotation_file_size: usize,
        date_format: &'static [BorrowedFormatItem<'static>],
    ) -> anyhow::Result<(Self, OrdinaryWorkerGuard)> {
        let (sender, receiver) = crossbeam_channel::bounded(128_000);
        let (shutdown_sender, shutdown_receiver) = crossbeam_channel::bounded(0);

        let worker = OrdinaryWorker::new(
            stdio,
            stored,
            logs_dir.to_path_buf(),
            ttl_hours,
            rotation_mins,
            rotation_file_size,
            date_format,
            receiver,
            shutdown_receiver,
        )?;

        let worker_guard =
            OrdinaryWorkerGuard::new(worker.worker_thread(), sender.clone(), shutdown_sender);

        Ok((
            Self {
                sender,
                date_format,
            },
            worker_guard,
        ))
    }

    fn insert_route(span_name: &str, attrs: &Attributes<'_>, ext: &mut ExtensionsMut) {
        match span_name {
            "app" | "acme" | "proxy" => {
                let mut visitor = DomainVisitor(None);
                attrs.record(&mut visitor);

                if let Some(route) = visitor.0 {
                    ext.insert(Route(route));
                }
            }
            "redirect" => {
                let mut visitor = HostVisitor(None);
                attrs.record(&mut visitor);

                if let Some(route) = visitor.0 {
                    ext.insert(Route(route));
                }
            }
            "tls" => {
                let mut visitor = SniVisitor(None);
                attrs.record(&mut visitor);

                if let Some(route) = visitor.0 {
                    ext.insert(Route(route));
                }
            }
            _ => (),
        }
    }
}

struct OrdinarySpans<'a> {
    internal: SmallVec<[(StrString<'a>, JsonVisitor<'a>); 6]>,
}

impl<'a> OrdinarySpans<'a> {
    fn new() -> Self {
        Self {
            internal: SmallVec::new(),
        }
    }

    fn insert(&mut self, key: StrString<'a>, val: JsonVisitor<'a>) {
        self.internal.push((key, val));
    }
}

impl serde::Serialize for OrdinarySpans<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut serializer = serializer.serialize_map(Some(self.internal.len()))?;

        for (key, val) in &self.internal {
            serializer.serialize_entry(key.as_str(), val)?;
        }

        serializer.end()
    }
}

struct OrdinaryEvent<'a> {
    lvl: SerializeLevel<'a>,
    ts: String,
    id: Uuid,
    spn: Option<OrdinarySpans<'a>>,
    fld: JsonVisitor<'a>,
}

impl serde::Serialize for OrdinaryEvent<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let size = if self.spn.is_some() { 5 } else { 4 };

        let mut serializer = serializer.serialize_map(Some(size))?;

        serializer.serialize_entry("id", &self.id)?;
        serializer.serialize_entry("ts", &self.ts)?;
        serializer.serialize_entry("lvl", &self.lvl)?;

        if let Some(spn) = &self.spn {
            serializer.serialize_entry("spn", &spn)?;
        }

        serializer.serialize_entry("fld", &self.fld)?;

        serializer.end()
    }
}

impl<S> Layer<S> for OrdinaryLayer
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        let span = ctx.span(id).expect("Span not found, this is a bug");
        let mut ext = span.extensions_mut();

        Self::insert_route(span.metadata().name(), attrs, &mut ext);

        if ext.get_mut::<JsonVisitor>().is_none() {
            let mut visitor = JsonVisitor::new(None);
            attrs.record(&mut visitor);

            ext.insert(visitor);
        }
    }

    fn on_record(&self, _: &Id, _: &Record<'_>, _: Context<'_, S>) {}

    #[allow(clippy::too_many_lines)]
    fn on_event(&self, event: &Event<'_>, ctx: Context<'_, S>) {
        thread_local! {
            static BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
            static UUID_V7_CONTEXT: RefCell<ContextV7> = const { RefCell::new(ContextV7::new()) };
        }

        let now = UtcDateTime::now();

        if let Ok(timestamp) = now.format(self.date_format) {
            BUF.with(|buf| {
                let borrow = buf.try_borrow_mut();
                let mut a;
                let mut b;

                let mut buf = if let Ok(buf) = borrow {
                    a = buf;
                    &mut *a
                } else {
                    b = Vec::new();
                    &mut b
                };

                let unix_ts_nanos = now.unix_timestamp_nanos();
                buf.put_i128(unix_ts_nanos);

                let metadata = event.metadata();
                let level = metadata.level();

                let initial = if let &tracing::metadata::Level::ERROR = level {
                    let mut meta = SmallVec::new();

                    if let Some(file) = metadata.file() {
                        meta.push((
                            StrString::Str("meta.file"),
                            serde_json::Value::String(file.into()),
                        ));
                    }

                    if let Some(line) = metadata.line() {
                        meta.push((
                            StrString::Str("meta.line"),
                            serde_json::Value::Number(line.into()),
                        ));
                    }

                    if let Some(module) = metadata.module_path() {
                        meta.push((
                            StrString::Str("meta.module"),
                            serde_json::Value::String(module.into()),
                        ));
                    }

                    Some(meta)
                } else {
                    None
                };

                let mut visitor = JsonVisitor::new(initial);
                event.record(&mut visitor);

                UUID_V7_CONTEXT.with(|uuid_ctx| {
                    let event_id = if let Ok(uuid_ctx) = uuid_ctx.try_borrow() {
                        Uuid::new_v7(timestamp::Timestamp::from_unix(
                            &*uuid_ctx,
                            now.unix_timestamp().cast_unsigned(),
                            now.nanosecond(),
                        ))
                    } else {
                        Uuid::now_v7()
                    };

                    let mut route = None;
                    let mut evt = OrdinaryEvent {
                        lvl: level.as_serde(),
                        ts: timestamp,
                        id: event_id,
                        spn: None,
                        fld: visitor,
                    };

                    if let Some(leaf_span) = ctx.lookup_current() {
                        for (i, span) in leaf_span.scope().from_root().enumerate() {
                            let mut ext = span.extensions_mut();

                            if route.is_none()
                                && let Some(Route(domain)) = ext.get_mut::<Route>()
                            {
                                route = Some(domain.clone());
                            }

                            if let Some(span_visitor) = ext.get_mut::<JsonVisitor>() {
                                span_visitor.set_i(i);
                                let span_name = if let Some(name) = &span_visitor.name {
                                    StrString::String(name.to_owned())
                                } else {
                                    StrString::Str(span.metadata().name())
                                };

                                if let Some(spn) = evt.spn.as_mut() {
                                    spn.insert(span_name, span_visitor.clone());
                                } else {
                                    let mut spn = OrdinarySpans::new();
                                    spn.insert(span_name, span_visitor.clone());
                                    evt.spn = Some(spn);
                                }
                            }
                        }
                    }

                    if let Err(err) = simd_json::to_writer(&mut buf, &evt) {
                        eprintln!("err: {err}, failed to serialize");
                    } else {
                        buf.push(b'\n');

                        if let Err(err) = self
                            .sender
                            .send(Msg::Line(route, Bytes::copy_from_slice(buf)))
                        {
                            eprintln!("err: {err}, failed to send");
                        }
                    }

                    buf.clear();
                });
            });
        }
    }
}
