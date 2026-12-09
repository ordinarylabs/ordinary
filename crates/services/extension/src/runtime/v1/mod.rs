// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

pub mod context;
pub mod events;
pub mod secrets;

use crate::OrdinaryExtension;
use bytes::Bytes;
pub use context::{
    Context, CtxApp, CtxConnection, CtxHeaders, CtxHost, CtxIp, CtxPath, CtxQuery, CtxRequest,
};
pub use events::WrappedSpan;
use hashbrown::{HashMap, HashSet};
use http::header::{AUTHORIZATION, COOKIE, PROXY_AUTHORIZATION, SET_COOKIE};
use http::{HeaderMap, StatusCode};
use ordinary_config::{ExtensionAccessPermission, HostExtensionConfig, OrdinaryAppConfig};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::Path;
use std::sync::Arc;
use wasmtime::component::{Component, HasSelf, Linker, Resource, ResourceTable, bindgen};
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
        "ordinary:host/context.ctx": Context,
        "ordinary:host/context.ctx-host": CtxHost,
        "ordinary:host/context.app": CtxApp,
        "ordinary:host/context.conn": CtxConnection,
        "ordinary:host/context.ip": CtxIp,
        "ordinary:host/context.req": CtxRequest,
        "ordinary:host/context.headers": CtxHeaders,
        "ordinary:host/context.path": CtxPath,
        "ordinary:host/context.query": CtxQuery,
    },
});

use ordinary::host::context::{
    HostApp, HostConn, HostCtx, HostCtxHost, HostHeaders, HostIp, HostPath, HostQuery, HostReq,
    IpAddr as HostIpAddr, Method as HostMethod,
};

impl HostIpAddr {
    fn from_addr(addr: &IpAddr) -> HostIpAddr {
        match addr {
            IpAddr::V4(v4) => {
                let segments: (u8, u8, u8, u8) = v4.octets().into();
                HostIpAddr::V4(segments)
            }
            IpAddr::V6(v6) => {
                let segments: (u16, u16, u16, u16, u16, u16, u16, u16) = v6.segments().into();
                HostIpAddr::V6(segments)
            }
        }
    }

    fn as_addr(&self) -> IpAddr {
        match self {
            HostIpAddr::V4(v4) => IpAddr::V4(Ipv4Addr::new(v4.0, v4.1, v4.2, v4.3)),
            HostIpAddr::V6(v6) => IpAddr::V6(Ipv6Addr::new(
                v6.0, v6.1, v6.2, v6.3, v6.4, v6.5, v6.6, v6.7,
            )),
        }
    }
}

impl HostMethod {
    fn from_http(method: &http::Method) -> Self {
        match *method {
            http::Method::GET => Self::Get,
            http::Method::HEAD => Self::Head,
            http::Method::POST => Self::Post,
            http::Method::PUT => Self::Put,
            http::Method::DELETE => Self::Delete,
            http::Method::CONNECT => Self::Connect,
            http::Method::OPTIONS => Self::Options,
            http::Method::TRACE => Self::Trace,
            http::Method::PATCH => Self::Patch,
            http::Method::QUERY => Self::Query,
            _ => Self::Other(method.to_string()),
        }
    }
}

pub struct ComponentRunStates {
    host: Option<String>,

    allowed_secrets: HashSet<String>,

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

impl ordinary::host::types::Host for ComponentRunStates {}

#[inline]
#[expect(clippy::too_many_arguments)]
async fn build_ctx(
    store: &mut Store<ComponentRunStates>,
    app_config: &OrdinaryAppConfig,
    ip: &IpAddr,
    port: u16,
    req_host: &str,
    method: &http::Method,
    rid: &str,
    headers: &HeaderMap,
    path: &str,
    matched_path: &str,
    path_params: Vec<(String, String)>,
    query: Option<&str>,
    body: Option<Vec<u8>>,
) -> anyhow::Result<Resource<Context>> {
    let inner = store.data_mut();

    let (host_domain, host) = match &inner.host {
        Some(domain) => (
            Some(domain.clone()),
            Some(HostCtxHost::new(inner, domain.clone()).await?),
        ),
        None => (None, None),
    };

    let domain = app_config.domain(host_domain.as_deref())?;

    // todo: cache the app resource and don't drop it
    let app = HostApp::new(
        inner,
        domain,
        app_config.version.clone(),
        app_config
            .internal_canonical
            .clone()
            .expect("'canonical' should've already been loaded"),
        match &app_config.globals {
            Some(globals) => {
                let mut list = vec![];
                for (k, v) in globals {
                    list.push((k.to_owned(), v.to_owned()));
                }
                list
            }
            None => vec![],
        },
    )
    .await?;

    let ip = HostIp::new(inner, HostIpAddr::from_addr(ip)).await?;
    let conn = HostConn::new(inner, ip, port).await?;

    let mut headers_list = vec![];

    for (name, value) in headers {
        if !matches!(
            *name,
            AUTHORIZATION | PROXY_AUTHORIZATION | COOKIE | SET_COOKIE
        ) && let Ok(value) = value.to_str()
        {
            headers_list.push((name.to_string(), value.to_string()));
        }
    }

    let headers = HostHeaders::new(inner, headers_list).await?;
    let path = HostPath::new(inner, path.into(), matched_path.into(), path_params).await?;
    let query = if let Some(query) = query {
        Some(HostQuery::new(inner, query.into()).await?)
    } else {
        None
    };

    let req = HostReq::new(
        inner,
        req_host.into(),
        rid.into(),
        HostMethod::from_http(method),
        headers,
        path,
        query,
        body,
    )
    .await?;
    let ctx = HostCtx::new(inner, host, app, conn, req).await?;

    Ok(ctx)
}

#[expect(clippy::too_many_arguments)]
pub async fn admin(
    ext: &OrdinaryExtension,
    app_config: &OrdinaryAppConfig,
    perms: Option<&[u8]>,
    ip: &IpAddr,
    port: u16,
    req_host: &str,
    method: &http::Method,
    rid: &str,
    headers: &HeaderMap,
    path: &str,
    matched_path: &str,
    path_params: Vec<(String, String)>,
    query: Option<&str>,
    body: Option<Vec<u8>>,
) -> anyhow::Result<(Bytes, u16, HashMap<String, String>)> {
    let mut lock = ext.extension_v1.lock().await;

    let Some((store, host)) = lock.as_mut() else {
        return Ok((
            Bytes::new(),
            StatusCode::SERVICE_UNAVAILABLE.as_u16(),
            HashMap::new(),
        ));
    };

    let ctx = build_ctx(
        store,
        app_config,
        ip,
        port,
        req_host,
        method,
        rid,
        headers,
        path,
        matched_path,
        path_params,
        query,
        body,
    )
    .await?;

    let result = host.interface0.call_raw_admin(store, ctx, perms).await?;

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
    host: Option<String>,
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

        host,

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
