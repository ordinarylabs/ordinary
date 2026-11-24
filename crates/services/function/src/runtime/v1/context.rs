// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use super::ComponentRunStates;
use super::ordinary::host::context::{
    Host, HostApp, HostConn, HostCtx, HostCtxHost, HostHeaders, HostIp, HostPath, HostQuery,
    HostReq, IpAddr as HostIpAddr, Method,
};
use hashbrown::HashMap;
use std::net::IpAddr;
use wasmtime::component::Resource;

pub struct Context {
    host: Option<Resource<CtxHost>>,
    app: Resource<CtxApp>,
    conn: Resource<CtxConnection>,
    req: Resource<CtxRequest>,
}

impl Host for ComponentRunStates {}

#[expect(clippy::unused_async_trait_impl)]
impl HostCtx for ComponentRunStates {
    async fn new(
        &mut self,
        host: Option<Resource<CtxHost>>,
        app: Resource<CtxApp>,
        conn: Resource<CtxConnection>,
        req: Resource<CtxRequest>,
    ) -> wasmtime::Result<Resource<Context>> {
        Ok(self.resource_table.push(Context {
            host,
            app,
            conn,
            req,
        })?)
    }

    async fn host(
        &mut self,
        rep: Resource<Context>,
    ) -> wasmtime::Result<Option<Resource<CtxHost>>> {
        let ctx = self.resource_table.get(&rep)?;
        if let Some(host) = &ctx.host {
            let host = Resource::new_own(host.rep());

            Ok(Some(host))
        } else {
            Ok(None)
        }
    }

    async fn app(&mut self, rep: Resource<Context>) -> wasmtime::Result<Resource<CtxApp>> {
        let ctx = self.resource_table.get(&rep)?;
        let app = Resource::new_own(ctx.app.rep());

        Ok(app)
    }

    async fn conn(&mut self, rep: Resource<Context>) -> wasmtime::Result<Resource<CtxConnection>> {
        let ctx = self.resource_table.get(&rep)?;
        let conn = Resource::new_own(ctx.conn.rep());

        Ok(conn)
    }

    async fn req(&mut self, rep: Resource<Context>) -> wasmtime::Result<Resource<CtxRequest>> {
        let ctx = self.resource_table.get(&rep)?;
        let req = Resource::new_own(ctx.req.rep());

        Ok(req)
    }

    async fn drop(&mut self, rep: Resource<Context>) -> wasmtime::Result<()> {
        let ctx = self.resource_table.delete(rep)?;

        if let Some(host) = ctx.host {
            let _ = self.resource_table.delete(host)?;
        }

        let _ = self.resource_table.delete(ctx.app)?;

        let conn = self.resource_table.delete(ctx.conn)?;
        let _ = self.resource_table.delete(conn.ip)?;

        let req = self.resource_table.delete(ctx.req)?;

        let _ = self.resource_table.delete(req.headers)?;
        let _ = self.resource_table.delete(req.path)?;
        if let Some(query) = req.query {
            let _ = self.resource_table.delete(query)?;
        }

        Ok(())
    }
}

pub struct CtxHost {
    domain: String,
}

#[expect(clippy::unused_async_trait_impl)]
impl HostCtxHost for ComponentRunStates {
    async fn new(&mut self, domain: String) -> wasmtime::Result<Resource<CtxHost>> {
        Ok(self.resource_table.push(CtxHost { domain })?)
    }

    async fn domain(&mut self, rep: Resource<CtxHost>) -> wasmtime::Result<String> {
        let app = self.resource_table.get(&rep)?;
        Ok(app.domain.clone())
    }

    async fn drop(&mut self, _: Resource<CtxHost>) -> wasmtime::Result<()> {
        // handled on primary context drop
        Ok(())
    }
}

pub struct CtxApp {
    domain: String,
    version: String,
    canonical: String,
    globals: HashMap<String, String>,
}

#[expect(clippy::unused_async_trait_impl)]
impl HostApp for ComponentRunStates {
    async fn new(
        &mut self,
        domain: String,
        version: String,
        canonical: String,
        globals: Vec<(String, String)>,
    ) -> wasmtime::Result<Resource<CtxApp>> {
        let mut map = HashMap::new();
        for (k, v) in globals {
            map.insert(k, v);
        }

        Ok(self.resource_table.push(CtxApp {
            domain,
            version,
            canonical,
            globals: map,
        })?)
    }

    async fn domain(&mut self, rep: Resource<CtxApp>) -> wasmtime::Result<String> {
        let app = self.resource_table.get(&rep)?;
        Ok(app.domain.clone())
    }

    async fn version(&mut self, rep: Resource<CtxApp>) -> wasmtime::Result<String> {
        let app = self.resource_table.get(&rep)?;
        Ok(app.version.clone())
    }

    async fn canonical(&mut self, rep: Resource<CtxApp>) -> wasmtime::Result<String> {
        let app = self.resource_table.get(&rep)?;
        Ok(app.canonical.clone())
    }

    async fn global(
        &mut self,
        rep: Resource<CtxApp>,
        name: String,
    ) -> wasmtime::Result<Option<String>> {
        let app = self.resource_table.get(&rep)?;
        Ok(app.globals.get(&name).map(ToOwned::to_owned))
    }

    async fn drop(&mut self, _: Resource<CtxApp>) -> wasmtime::Result<()> {
        // handled on primary context drop
        Ok(())
    }
}

pub struct CtxConnection {
    ip: Resource<CtxIp>,
    port: u16,
}

#[expect(clippy::unused_async_trait_impl)]
impl HostConn for ComponentRunStates {
    async fn new(
        &mut self,
        ip: Resource<CtxIp>,
        port: u16,
    ) -> wasmtime::Result<Resource<CtxConnection>> {
        Ok(self.resource_table.push(CtxConnection { ip, port })?)
    }

    async fn ip(&mut self, rep: Resource<CtxConnection>) -> wasmtime::Result<Resource<CtxIp>> {
        let conn = self.resource_table.get(&rep)?;
        let ip = Resource::new_own(conn.ip.rep());

        Ok(ip)
    }

    async fn port(&mut self, rep: Resource<CtxConnection>) -> wasmtime::Result<u16> {
        let conn = self.resource_table.get(&rep)?;
        Ok(conn.port)
    }

    async fn drop(&mut self, _: Resource<CtxConnection>) -> wasmtime::Result<()> {
        // handled on primary context drop
        Ok(())
    }
}

pub struct CtxIp {
    ip: IpAddr,
}

#[expect(clippy::unused_async_trait_impl)]
impl HostIp for ComponentRunStates {
    async fn new(&mut self, addr: HostIpAddr) -> wasmtime::Result<Resource<CtxIp>> {
        Ok(self.resource_table.push(CtxIp { ip: addr.as_addr() })?)
    }

    async fn to_string(&mut self, rep: Resource<CtxIp>) -> wasmtime::Result<String> {
        let ip = self.resource_table.get(&rep)?;
        Ok(ip.ip.to_string())
    }

    async fn drop(&mut self, _: Resource<CtxIp>) -> wasmtime::Result<()> {
        // handled on primary context drop
        Ok(())
    }
}

pub struct CtxRequest {
    host: String,
    id: String,
    method: Method,
    headers: Resource<CtxHeaders>,
    path: Resource<CtxPath>,
    query: Option<Resource<CtxQuery>>,
    body: Option<Vec<u8>>,
}

#[expect(clippy::unused_async_trait_impl)]
impl HostReq for ComponentRunStates {
    async fn new(
        &mut self,
        host: String,
        id: String,
        method: Method,
        headers: Resource<CtxHeaders>,
        path: Resource<CtxPath>,
        query: Option<Resource<CtxQuery>>,
        body: Option<Vec<u8>>,
    ) -> wasmtime::Result<Resource<CtxRequest>> {
        Ok(self.resource_table.push(CtxRequest {
            host,
            id,
            method,
            headers,
            path,
            query,
            body,
        })?)
    }

    async fn host(&mut self, rep: Resource<CtxRequest>) -> wasmtime::Result<String> {
        let req = self.resource_table.get(&rep)?;
        Ok(req.host.clone())
    }

    async fn id(&mut self, rep: Resource<CtxRequest>) -> wasmtime::Result<String> {
        let req = self.resource_table.get(&rep)?;
        Ok(req.id.clone())
    }

    async fn method(&mut self, rep: Resource<CtxRequest>) -> wasmtime::Result<Method> {
        let req = self.resource_table.get(&rep)?;
        Ok(req.method.clone())
    }

    async fn headers(
        &mut self,
        rep: Resource<CtxRequest>,
    ) -> wasmtime::Result<Resource<CtxHeaders>> {
        let req = self.resource_table.get(&rep)?;
        let headers = Resource::new_own(req.headers.rep());

        Ok(headers)
    }

    async fn path(&mut self, rep: Resource<CtxRequest>) -> wasmtime::Result<Resource<CtxPath>> {
        let req = self.resource_table.get(&rep)?;
        let path = Resource::new_own(req.path.rep());

        Ok(path)
    }

    async fn query(
        &mut self,
        rep: Resource<CtxRequest>,
    ) -> wasmtime::Result<Option<Resource<CtxQuery>>> {
        let req = self.resource_table.get(&rep)?;
        let query = req
            .query
            .as_ref()
            .map(|query| Resource::new_own(query.rep()));

        Ok(query)
    }

    async fn body(&mut self, rep: Resource<CtxRequest>) -> wasmtime::Result<Option<Vec<u8>>> {
        let req = self.resource_table.get(&rep)?;
        Ok(req.body.clone())
    }

    async fn drop(&mut self, _: Resource<CtxRequest>) -> wasmtime::Result<()> {
        // handled on primary context drop
        Ok(())
    }
}

pub struct CtxHeaders {
    inner: HashMap<String, String>,
}

#[expect(clippy::unused_async_trait_impl)]
impl HostHeaders for ComponentRunStates {
    async fn new(
        &mut self,
        headers: Vec<(String, String)>,
    ) -> wasmtime::Result<Resource<CtxHeaders>> {
        let mut inner = HashMap::new();

        for (name, value) in headers {
            inner.insert(name, value);
        }

        Ok(self.resource_table.push(CtxHeaders { inner })?)
    }

    async fn get(
        &mut self,
        rep: Resource<CtxHeaders>,
        name: String,
    ) -> wasmtime::Result<Option<String>> {
        let headers = self.resource_table.get(&rep)?;

        Ok(headers.inner.get(&name).map(ToOwned::to_owned))
    }

    async fn drop(&mut self, _: Resource<CtxHeaders>) -> wasmtime::Result<()> {
        // handled on primary context drop
        Ok(())
    }
}

pub struct CtxPath {
    raw: String,
    matched: String,
    params: HashMap<String, String>,
}

#[expect(clippy::unused_async_trait_impl)]
impl HostPath for ComponentRunStates {
    async fn new(
        &mut self,
        raw: String,
        matched: String,
        params: Vec<(String, String)>,
    ) -> wasmtime::Result<Resource<CtxPath>> {
        let mut inner = HashMap::new();

        for (name, value) in params {
            inner.insert(name, value);
        }

        Ok(self.resource_table.push(CtxPath {
            raw,
            matched,
            params: inner,
        })?)
    }

    async fn raw(&mut self, rep: Resource<CtxPath>) -> wasmtime::Result<String> {
        let segments = self.resource_table.get(&rep)?;
        Ok(segments.raw.clone())
    }

    async fn matched(&mut self, rep: Resource<CtxPath>) -> wasmtime::Result<String> {
        let segments = self.resource_table.get(&rep)?;
        Ok(segments.matched.clone())
    }

    async fn get(
        &mut self,
        rep: Resource<CtxPath>,
        name: String,
    ) -> wasmtime::Result<Option<String>> {
        let segments = self.resource_table.get(&rep)?;
        Ok(segments.params.get(&name).map(ToOwned::to_owned))
    }

    async fn drop(&mut self, _: Resource<CtxPath>) -> wasmtime::Result<()> {
        // handled on primary context drop
        Ok(())
    }
}

pub struct CtxQuery {
    raw: String,
    pairs: Option<HashMap<String, String>>,
    list_pairs: Option<HashMap<String, Vec<String>>>,
}

#[expect(clippy::unused_async_trait_impl)]
impl HostQuery for ComponentRunStates {
    async fn new(&mut self, raw: String) -> wasmtime::Result<Resource<CtxQuery>> {
        Ok(self.resource_table.push(CtxQuery {
            raw,
            pairs: None,
            list_pairs: None,
        })?)
    }

    async fn raw(&mut self, rep: Resource<CtxQuery>) -> wasmtime::Result<String> {
        let query = self.resource_table.get(&rep)?;
        Ok(query.raw.clone())
    }

    async fn get(
        &mut self,
        rep: Resource<CtxQuery>,
        name: String,
    ) -> wasmtime::Result<Option<String>> {
        let query = self.resource_table.get_mut(&rep)?;

        let val = if let Some(params) = &query.pairs {
            params.get(&name).cloned()
        } else {
            let params: HashMap<String, String> = serde_urlencoded::from_str(&query.raw)?;
            let val = params.get(&name).cloned();

            query.pairs = Some(params);

            val
        };

        Ok(val)
    }

    async fn get_list(
        &mut self,
        rep: Resource<CtxQuery>,
        name: String,
    ) -> wasmtime::Result<Option<Vec<String>>> {
        let query = self.resource_table.get_mut(&rep)?;

        let val = if let Some(params) = &query.list_pairs {
            params.get(&name).cloned()
        } else {
            let params: HashMap<String, Vec<String>> = serde_html_form::from_str(&query.raw)?;
            let val = params.get(&name).cloned();

            query.list_pairs = Some(params);

            val
        };

        Ok(val)
    }

    async fn drop(&mut self, _: Resource<CtxQuery>) -> wasmtime::Result<()> {
        // handled on primary context drop
        Ok(())
    }
}
