// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::tracing::writer::OrdinaryWriter;
use bytes::Bytes;
use crossbeam_channel::{Receiver, RecvError, SendTimeoutError, Sender, TryRecvError};
use hashbrown::HashMap;
use std::io;
use std::io::Write;
use std::path::PathBuf;
use std::thread::JoinHandle;
use std::time::Duration;
use time::format_description::BorrowedFormatItem;

#[derive(Debug)]
pub enum Msg {
    /// `(domain, payload)`
    Line(Option<String>, Bytes),
    Shutdown,
    /// `(primary_domain, additional_domains)`
    AddRoute(String, Vec<String>),
    /// `(primary_domain, additional_domains)`
    RemoveRoute(String, Vec<String>),
}

pub struct Route(pub(super) String);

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
    pub fn new(handle: JoinHandle<()>, sender: Sender<Msg>, shutdown: Sender<()>) -> Self {
        Self {
            _guard: Some(handle),
            sender,
            shutdown,
        }
    }

    pub fn add_route(
        &self,
        primary_domain: String,
        additional_domains: Vec<String>,
    ) -> anyhow::Result<()> {
        self.sender
            .send(Msg::AddRoute(primary_domain, additional_domains))?;
        Ok(())
    }

    pub fn remove_route(
        &self,
        primary_domain: String,
        additional_domains: Vec<String>,
    ) -> anyhow::Result<()> {
        self.sender
            .send(Msg::RemoveRoute(primary_domain, additional_domains))?;
        Ok(())
    }
}

pub struct OrdinaryWorker {
    stdio: bool,
    stored: bool,

    logs_dir: PathBuf,

    ttl_hours: u16,
    rotation_mins: u16,
    rotation_file_size: usize,
    date_format: &'static [BorrowedFormatItem<'static>],

    stdio_writer: io::Stdout,
    router: HashMap<String, usize>,
    writers: Vec<Option<OrdinaryWriter>>,
    system_writer: OrdinaryWriter,

    receiver: Receiver<Msg>,
    shutdown: Receiver<()>,
}

impl OrdinaryWorker {
    #[expect(clippy::too_many_arguments)]
    pub fn new(
        stdio: bool,
        stored: bool,
        logs_dir: PathBuf,
        ttl_hours: u16,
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
            ttl_hours,
            rotation_mins,
            rotation_file_size,
            date_format,
        )?;

        Ok(Self {
            stdio,
            stored,
            logs_dir,
            ttl_hours,
            rotation_mins,
            rotation_file_size,
            date_format,
            stdio_writer: io::stdout(),
            router,
            writers,
            system_writer,
            receiver,
            shutdown,
        })
    }

    fn write_to_route(&mut self, route: Option<&String>, msg: &Bytes) -> io::Result<()> {
        if let Some(route) = route
            && let Some(idx) = self.router.get(route)
            && let Some(file) = self.writers.get_mut(*idx)
            && let Some(file) = file
        {
            file.write_all(msg.as_ref())
        } else {
            self.system_writer.write_all(msg.as_ref())
        }
    }

    fn write_to_stdio(&mut self, msg: &Bytes) -> io::Result<()> {
        self.stdio_writer.write_all(&msg.as_ref()[16..])
    }

    fn flush_all(&mut self) -> io::Result<()> {
        self.system_writer.flush()?;

        for writer in self.writers.iter_mut().flatten() {
            writer.flush()?;
        }

        Ok(())
    }

    fn add_route(&mut self, primary_domain: &String, additional_domains: &Vec<String>) {
        match OrdinaryWriter::new(
            &self.logs_dir,
            primary_domain,
            self.ttl_hours,
            self.rotation_mins,
            self.rotation_file_size,
            self.date_format,
        ) {
            Ok(writer) => {
                self.writers.push(Some(writer));
                let idx = self.writers.len() - 1;

                self.router.insert(primary_domain.to_owned(), idx);

                for cname in additional_domains {
                    self.router.insert(cname.to_owned(), idx);
                }
            }
            Err(err) => {
                eprintln!("{err}");
            }
        }
    }

    fn remove_route(&mut self, primary_domain: &String, additional_domains: &Vec<String>) {
        self.router.remove(primary_domain);

        for cname in additional_domains {
            self.router.remove(cname);
        }

        if let Some(idx) = self.router.get(primary_domain) {
            if let Some(writer) = self.writers.get_mut(*idx)
                && let Some(writer) = writer
                && let Err(err) = writer.erase()
            {
                tracing::error!(%err, file = %file!(), line = %line!());
            }

            if self.writers.len() > *idx {
                self.writers[*idx] = None;
            }
        }
    }

    fn handle_recv(&mut self, result: &Result<Msg, RecvError>) -> io::Result<WorkerState> {
        match result {
            Ok(Msg::Line(route, msg)) => {
                if self.stored {
                    self.write_to_route(route.as_ref(), msg)?;
                }
                if self.stdio {
                    self.write_to_stdio(msg)?;
                }
                Ok(WorkerState::Continue)
            }
            Ok(Msg::AddRoute(route, cnames)) => {
                if self.stored {
                    self.add_route(route, cnames);
                }
                Ok(WorkerState::Continue)
            }
            Ok(Msg::RemoveRoute(route, cnames)) => {
                if self.stored {
                    self.remove_route(route, cnames);
                }
                Ok(WorkerState::Continue)
            }
            Ok(Msg::Shutdown) => Ok(WorkerState::Shutdown),
            Err(_) => Ok(WorkerState::Disconnected),
        }
    }

    fn handle_try_recv(&mut self, result: &Result<Msg, TryRecvError>) -> io::Result<WorkerState> {
        match result {
            Ok(Msg::Line(route, msg)) => {
                if self.stored {
                    self.write_to_route(route.as_ref(), msg)?;
                }
                if self.stdio {
                    self.write_to_stdio(msg)?;
                }
                Ok(WorkerState::Continue)
            }
            Ok(Msg::AddRoute(route, cnames)) => {
                if self.stored {
                    self.add_route(route, cnames);
                }
                Ok(WorkerState::Continue)
            }
            Ok(Msg::RemoveRoute(route, cnames)) => {
                if self.stored {
                    self.remove_route(route, cnames);
                }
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

    pub(super) fn worker_thread(mut self) -> JoinHandle<()> {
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
