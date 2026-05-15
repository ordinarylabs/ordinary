// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::tracing::visitor::{DomainVisitor, HostVisitor, JsonVisitor, SniVisitor};
use crate::tracing::writer::OrdinaryWriter;
use bytes::{BufMut, Bytes};
use crossbeam_channel::{Receiver, RecvError, SendTimeoutError, Sender, TryRecvError};
use hashbrown::HashMap;
use serde::Serialize;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::io;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::Duration;
use time::UtcDateTime;
use time::format_description::BorrowedFormatItem;
use tracing_core::span::{Attributes, Id, Record};
use tracing_core::{Event, Subscriber};
use tracing_serde::{AsSerde, SerializeLevel};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;
use tracing_subscriber::registry::{ExtensionsMut, LookupSpan};

#[derive(Debug)]
enum Msg {
    /// (domain, payload)
    Line(Option<String>, Bytes),
    Shutdown,
    /// (domain, cnames)
    AddRoute(String, Vec<String>),
}

struct Route(String);

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(crate) enum WorkerState {
    Empty,
    Disconnected,
    Continue,
    Shutdown,
}

#[must_use]
#[derive(Debug)]
pub struct OrdinaryWorkerGuard {
    _guard: Option<JoinHandle<()>>,
    sender: Sender<Msg>,
    shutdown: Sender<()>,
}

impl Drop for OrdinaryWorkerGuard {
    fn drop(&mut self) {
        match self
            .sender
            .send_timeout(Msg::Shutdown, Duration::from_millis(100))
        {
            Ok(()) => {
                let _ = self.shutdown.send_timeout((), Duration::from_secs(1));
            }
            Err(SendTimeoutError::Disconnected(_)) => (),
            Err(SendTimeoutError::Timeout(e)) => {
                eprintln!("Failed to send shutdown signal to logging worker. Error: {e:?}");
            }
        }
    }
}

impl OrdinaryWorkerGuard {
    fn new(handle: JoinHandle<()>, sender: Sender<Msg>, shutdown: Sender<()>) -> Self {
        Self {
            _guard: Some(handle),
            sender,
            shutdown,
        }
    }

    pub fn add_route(&self, domain: String, cnames: Vec<String>) -> anyhow::Result<()> {
        self.sender.send(Msg::AddRoute(domain, cnames))?;
        Ok(())
    }
}

struct OrdinaryWorker {
    logs_dir: PathBuf,

    rotation_mins: u16,
    rotation_file_size: usize,
    date_format: &'static [BorrowedFormatItem<'static>],

    router: HashMap<String, usize>,
    writers: Vec<OrdinaryWriter>,
    system_writer: OrdinaryWriter,

    receiver: Receiver<Msg>,
    shutdown: Receiver<()>,
}

impl OrdinaryWorker {
    fn new(
        logs_dir: PathBuf,
        rotation_mins: u16,
        rotation_file_size: usize,
        date_format: &'static [BorrowedFormatItem<'static>],
        receiver: Receiver<Msg>,
        shutdown: Receiver<()>,
    ) -> anyhow::Result<Self> {
        let router = HashMap::new();
        let writers = vec![];
        let system_writer = OrdinaryWriter::new(
            &logs_dir,
            "system",
            rotation_mins,
            rotation_file_size,
            date_format,
        )?;

        Ok(Self {
            logs_dir,
            rotation_mins,
            rotation_file_size,
            date_format,
            router,
            writers,
            system_writer,
            receiver,
            shutdown,
        })
    }

    #[allow(clippy::ref_option)]
    fn write_to_route(&mut self, route: &Option<String>, msg: &Bytes) -> io::Result<()> {
        if let Some(route) = route
            && let Some(idx) = self.router.get(route)
            && let Some(file) = self.writers.get_mut(*idx)
        {
            file.write_all(msg.as_ref())
        } else {
            self.system_writer.write_all(msg.as_ref())
        }
    }

    fn flush_all(&mut self) -> io::Result<()> {
        self.system_writer.flush()?;

        for writer in &mut self.writers {
            writer.flush()?;
        }

        Ok(())
    }

    fn add_route(&mut self, domain: &String, cnames: &Vec<String>) {
        match OrdinaryWriter::new(
            &self.logs_dir,
            domain,
            self.rotation_mins,
            self.rotation_file_size,
            self.date_format,
        ) {
            Ok(writer) => {
                self.writers.push(writer);
                let idx = self.writers.len() - 1;

                self.router.insert(domain.to_owned(), idx);

                for cname in cnames {
                    self.router.insert(cname.to_owned(), idx);
                }
            }
            Err(err) => {
                eprintln!("{err}");
            }
        }
    }

    fn handle_recv(&mut self, result: &Result<Msg, RecvError>) -> io::Result<WorkerState> {
        match result {
            Ok(Msg::Line(route, msg)) => {
                self.write_to_route(route, msg)?;
                Ok(WorkerState::Continue)
            }
            Ok(Msg::AddRoute(route, cnames)) => {
                self.add_route(route, cnames);
                Ok(WorkerState::Continue)
            }
            Ok(Msg::Shutdown) => Ok(WorkerState::Shutdown),
            Err(_) => Ok(WorkerState::Disconnected),
        }
    }

    fn handle_try_recv(&mut self, result: &Result<Msg, TryRecvError>) -> io::Result<WorkerState> {
        match result {
            Ok(Msg::Line(route, msg)) => {
                self.write_to_route(route, msg)?;
                Ok(WorkerState::Continue)
            }
            Ok(Msg::AddRoute(route, cnames)) => {
                self.add_route(route, cnames);
                Ok(WorkerState::Continue)
            }
            Ok(Msg::Shutdown) => Ok(WorkerState::Shutdown),
            Err(TryRecvError::Empty) => Ok(WorkerState::Empty),
            Err(TryRecvError::Disconnected) => Ok(WorkerState::Disconnected),
        }
    }

    fn work(&mut self) -> io::Result<WorkerState> {
        // Worker thread yields here if receive buffer is empty
        let mut worker_state = self.handle_recv(&self.receiver.recv())?;

        while worker_state == WorkerState::Continue {
            let try_recv_result = self.receiver.try_recv();
            let handle_result = self.handle_try_recv(&try_recv_result);
            worker_state = handle_result?;
        }

        self.flush_all()?;
        Ok(worker_state)
    }

    fn worker_thread(mut self) -> JoinHandle<()> {
        std::thread::Builder::new()
            .name("ordinary-appender".into())
            .spawn(move || {
                loop {
                    match self.work() {
                        Ok(WorkerState::Continue | WorkerState::Empty) | Err(_) => {}
                        Ok(WorkerState::Shutdown | WorkerState::Disconnected) => {
                            let _ = self.shutdown.recv();
                            break;
                        }
                    }
                }
                if let Err(e) = self.flush_all() {
                    eprintln!("Failed to flush. Error: {e}");
                }
            })
            .expect("failed to spawn `ordinary-appender` worker thread")
    }
}

pub struct OrdinaryLayer {
    sender: Sender<Msg>,
    date_format: &'static [BorrowedFormatItem<'static>],
}

impl OrdinaryLayer {
    pub fn new(
        logs_dir: &Path,
        rotation_mins: u16,
        rotation_file_size: usize,
        date_format: &'static [BorrowedFormatItem<'static>],
    ) -> anyhow::Result<(Self, OrdinaryWorkerGuard)> {
        let (sender, receiver) = crossbeam_channel::bounded(128_000);
        let (shutdown_sender, shutdown_receiver) = crossbeam_channel::bounded(0);

        let worker = OrdinaryWorker::new(
            logs_dir.to_path_buf(),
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
            "app" | "acme" => {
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

#[derive(Serialize)]
struct OrdinaryEvent<'a> {
    ts: String,
    lvl: SerializeLevel<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    spn: Option<BTreeMap<&'a str, JsonVisitor<'a>>>,
    fld: JsonVisitor<'a>,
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
            let mut visitor = JsonVisitor::new();
            attrs.record(&mut visitor);

            ext.insert(visitor);
        }
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, ctx: Context<'_, S>) {
        let span = ctx.span(id).expect("Span not found, this is a bug");
        let mut ext = span.extensions_mut();

        if let Some(visitor) = ext.get_mut::<JsonVisitor>() {
            values.record(visitor);
        }
    }

    fn on_event(&self, event: &Event<'_>, ctx: Context<'_, S>) {
        thread_local! {
            static BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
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

                buf.put_i64(now.unix_timestamp());

                let mut visitor = JsonVisitor::new();
                event.record(&mut visitor);

                let mut route = None;
                let mut evt = OrdinaryEvent {
                    ts: timestamp,
                    lvl: event.metadata().level().as_serde(),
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

                            if let Some(spn) = evt.spn.as_mut() {
                                spn.insert(span.metadata().name(), span_visitor.clone());
                            } else {
                                let mut spn = BTreeMap::new();
                                spn.insert(span.metadata().name(), span_visitor.clone());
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
        }
    }
}
