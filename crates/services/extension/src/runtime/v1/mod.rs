// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

pub mod events;
pub mod secrets;

use crate::OrdinaryExtension;
use bytes::Bytes;
pub use events::WrappedSpan;
use hashbrown::{HashMap, HashSet};
use http::StatusCode;
use ordinary_config::{ExtensionAccessPermission, HostExtensionConfig};
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use wasmtime::component::{Component, HasSelf, Linker, ResourceTable, bindgen};
use wasmtime::{Engine, Store};
use wasmtime_wasi::sockets::SocketAddrUse;
use wasmtime_wasi::{FsPerms, WasiCtx, WasiCtxView, WasiView};

bindgen!({
    path: "./src/runtime/v1/host.wit",
    world: "host",
    exports: { default: async },
    imports: { default: async | trappable },
    with: {
        "ordinary:host/events.span": WrappedSpan,
    },
});

pub struct ComponentRunStates {
    pub wasi_ctx: WasiCtx,
    pub resource_table: ResourceTable,

    allowed_secrets: HashSet<String>,
}

impl WasiView for ComponentRunStates {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi_ctx,
            table: &mut self.resource_table,
        }
    }
}

impl ordinary::host::types::Host for ComponentRunStates {}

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
            tracing::error!(%err, file = %file!(), line = %line!());
            Ok((
                Bytes::new(),
                StatusCode::INTERNAL_SERVER_ERROR.as_u16(),
                HashMap::new(),
            ))
        }
    }
}

pub async fn instantiate(
    config: &HostExtensionConfig,
    base_path: &Path,
    engine: &Engine,
    component: &Component,
) -> anyhow::Result<(Store<ComponentRunStates>, Host_)> {
    let mut linker = Linker::new(engine);

    Host_::add_to_linker::<_, HasSelf<_>>(&mut linker, |s| s)?;
    wasmtime_wasi::p2::add_to_linker_async(&mut linker)?;

    let mut wasi_builder = WasiCtx::builder();

    if let Some(cwd) = &config.cwd {
        wasi_builder.initial_cwd(cwd);
    }

    if let Some(access) = &config.access {
        let has_inherited_net = false;

        let mut tcp_addrs: HashSet<SocketAddr> = HashSet::new();
        let mut udp_addrs: HashSet<SocketAddr> = HashSet::new();

        for access in access {
            match access {
                ExtensionAccessPermission::Stdout => {
                    wasi_builder.inherit_stdout();
                }
                ExtensionAccessPermission::Stderr => {
                    wasi_builder.inherit_stderr();
                }
                ExtensionAccessPermission::Network => {
                    wasi_builder.inherit_network();
                    wasi_builder.allow_ip_name_lookup(true);
                    wasi_builder.allow_tcp(true);
                    wasi_builder.allow_udp(true);
                }
                ExtensionAccessPermission::TcpSocket(addr) => {
                    wasi_builder.allow_tcp(true);
                    tcp_addrs.insert(addr.parse()?);
                }
                ExtensionAccessPermission::UdpSocket(addr) => {
                    wasi_builder.allow_udp(true);
                    udp_addrs.insert(addr.parse()?);
                }
                ExtensionAccessPermission::DirectoryMapping(host, guest, write) => {
                    wasi_builder.preopened_dir(
                        base_path.join("fs").join(host),
                        guest,
                        if *write {
                            FsPerms::ReadWrite
                        } else {
                            FsPerms::ReadOnly
                        },
                    )?;
                }
            }
        }

        if !has_inherited_net && !tcp_addrs.is_empty() && !udp_addrs.is_empty() {
            let tcp_addrs = Arc::new(tcp_addrs);
            let udp_addrs = Arc::new(udp_addrs);

            wasi_builder.socket_addr_check(move |addr, usage| {
                Box::pin({
                    let udp_addrs_clone = udp_addrs.clone();
                    let tcp_addrs_clone = tcp_addrs.clone();

                    async move {
                        match usage {
                            SocketAddrUse::TcpAccept
                            | SocketAddrUse::TcpBind
                            | SocketAddrUse::TcpConnect
                            | SocketAddrUse::TcpListen => tcp_addrs_clone.contains(&addr),
                            SocketAddrUse::UdpBind
                            | SocketAddrUse::UdpReceive
                            | SocketAddrUse::UdpSend => udp_addrs_clone.contains(&addr),
                        }
                    }
                })
            });
        }
    }

    let wasi = wasi_builder.build();

    let state = ComponentRunStates {
        wasi_ctx: wasi,
        resource_table: ResourceTable::new(),

        allowed_secrets: config
            .secrets
            .clone()
            .unwrap_or_default()
            .iter()
            .cloned()
            .collect::<HashSet<String>>(),
    };
    let mut store = Store::new(engine, state);

    let host = Host_::instantiate_async(&mut store, component, &linker).await?;

    Ok((store, host))
}
