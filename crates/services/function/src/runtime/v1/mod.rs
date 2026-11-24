// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

pub mod accounts;
pub mod context;
pub mod database;
pub mod events;
pub mod extensions;
pub mod functions;
pub mod secrets;

use anyhow::anyhow;
use bytes::Bytes;
use hashbrown::{HashMap, HashSet};
use http::{HeaderMap, StatusCode};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;
use wasmtime::{
    Engine, Store,
    component::{Linker, ResourceTable},
};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

use http::header::{AUTHORIZATION, COOKIE, PROXY_AUTHORIZATION, SET_COOKIE};

use crate::{AllowedDatabaseModelOps, AllowedExtensionOps, OrdinaryFunction};
pub use context::{
    Context, CtxApp, CtxConnection, CtxHeaders, CtxHost, CtxIp, CtxPath, CtxQuery, CtxRequest,
};
pub use database::{CtxBoxedRefDepth, TxChannel};
pub use events::WrappedSpan;

use wasmtime::component::{Component, HasSelf, Resource, bindgen};

bindgen!({
    path: "./src/runtime/v1/host.wit",
    world: "host",
    exports: { default: async },
    imports: { default: async | trappable },
    with: {
        "ordinary:host/events.span": WrappedSpan,
        "ordinary:host/database.raw-db": TxChannel,
        "ordinary:host/database.boxed-ref-depth": CtxBoxedRefDepth,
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
use ordinary::host::types::RenderMode;

use ordinary_auth::OrdinaryAuth;
use ordinary_config::{FfiConfig, OrdinaryAppConfig};
use ordinary_extension::OrdinaryExtension;
use ordinary_storage::OrdinaryStorage;
use ordinary_types::Kind;

use crate::RenderMode as ExposedRenderMode;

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

    auth: Arc<OrdinaryAuth>,
    storage: Arc<OrdinaryStorage>,
    extensions: Arc<HashMap<String, OrdinaryExtension>>,

    can_set_claims: bool,

    allowed_secrets: HashSet<String>,

    allowed_database_model_ops: Arc<AllowedDatabaseModelOps>,
    allowed_extension_ops: Arc<AllowedExtensionOps>,

    can_model_access: bool,

    ffi: FfiConfig,
    claims: Kind,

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
    domain: String,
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

    let host = match &inner.host {
        Some(domain) => Some(HostCtxHost::new(inner, domain.clone()).await?),
        None => None,
    };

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

#[inline]
#[expect(clippy::too_many_arguments)]
pub async fn call(
    function: &OrdinaryFunction,
    args: Bytes,
    claims: Option<Bytes>,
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
    let args = OrdinaryFunction::format_to(&function.ffi, args, &function.input)?;

    let mut lock = function.host_v1.lock().await;

    {
        let Some((store, host)) = lock.as_mut() else {
            return Ok((
                Bytes::new(),
                StatusCode::SERVICE_UNAVAILABLE.as_u16(),
                HashMap::new(),
            ));
        };

        let ctx = build_ctx(
            store,
            function.domain.clone(),
            &function.app_config,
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

        let claims = if function.fn_config.protected == Some(true)
            && let Some(claims) = claims
        {
            let claims = OrdinaryFunction::format_to(&function.ffi, claims, &function.claims)?;
            Some(claims)
        } else {
            None
        };

        let result = host
            .interface0
            .call_raw_call(store, ctx, args.as_ref(), claims.as_deref())
            .await?;

        match result {
            Ok((res, code, metadata)) => {
                let res = OrdinaryFunction::normalize_from(
                    &function.ffi,
                    Bytes::copy_from_slice(res.as_ref()),
                    &function.output,
                )?;

                let mut map = HashMap::new();

                for (k, v) in metadata {
                    map.insert(k, v);
                }

                Ok((res, code, map))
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
}

#[inline]
#[expect(clippy::too_many_arguments)]
pub async fn render(
    function: &OrdinaryFunction,
    args: Bytes,
    mode: ExposedRenderMode,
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
    let args = OrdinaryFunction::format_to(&function.ffi, args, &function.input)?;

    let mut lock = function.host_v1.lock().await;

    {
        let Some((store, host)) = lock.as_mut() else {
            return Ok((
                Bytes::new(),
                StatusCode::SERVICE_UNAVAILABLE.as_u16(),
                HashMap::new(),
            ));
        };

        let call_ctx = build_ctx(
            store,
            function.domain.clone(),
            &function.app_config,
            ip,
            port,
            req_host,
            method,
            rid,
            headers,
            path,
            matched_path,
            path_params.clone(),
            query,
            body.clone(),
        )
        .await?;

        let ctx = build_ctx(
            store,
            function.domain.clone(),
            &function.app_config,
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

        let mode = match mode {
            ExposedRenderMode::Input(call_claims) => {
                RenderMode::Input((call_ctx, call_claims.map(|c| c.to_vec())))
            }
        };

        let result = host
            .interface0
            .call_raw_render(store, ctx, args.as_ref(), &mode)
            .await?;

        match result {
            Ok((res, code, metadata)) => {
                let res = OrdinaryFunction::normalize_from(
                    &function.ffi,
                    Bytes::copy_from_slice(res.as_ref()),
                    &function.output,
                )?;

                let mut map = HashMap::new();

                for (k, v) in metadata {
                    map.insert(k, v);
                }

                Ok((res, code, map))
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
}

#[expect(clippy::too_many_arguments)]
pub async fn instantiate(
    engine: &Engine,
    component: &Component,

    host: Option<String>,

    auth: Arc<OrdinaryAuth>,
    storage: Arc<OrdinaryStorage>,
    secrets: Option<Vec<String>>,
    extensions: Arc<HashMap<String, OrdinaryExtension>>,

    claims: Kind,
    can_set_claims: bool,

    allowed_database_model_ops: Arc<AllowedDatabaseModelOps>,
    allowed_extension_ops: Arc<AllowedExtensionOps>,

    can_model_access: bool,

    ffi: FfiConfig,
) -> anyhow::Result<(Store<ComponentRunStates>, Host_)> {
    let mut linker = Linker::new(engine);

    Host_::add_to_linker::<_, HasSelf<_>>(&mut linker, |s| s)?;
    wasmtime_wasi::p2::add_to_linker_async(&mut linker)?;

    let wasi = WasiCtx::builder().build();

    let state = ComponentRunStates {
        host,

        claims,

        auth,
        storage,
        extensions,

        can_set_claims,

        allowed_secrets: secrets
            .unwrap_or_default()
            .iter()
            .cloned()
            .collect::<HashSet<String>>(),

        allowed_database_model_ops,
        allowed_extension_ops,

        can_model_access,

        ffi,

        wasi_ctx: wasi,
        resource_table: ResourceTable::new(),
    };
    let mut store = Store::new(engine, state);

    let host = Host_::instantiate_async(&mut store, component, &linker).await?;

    host.interface0
        .call_raw_setup(&mut store)
        .await?
        .map_err(|err| anyhow!(err))?;

    Ok((store, host))
}
