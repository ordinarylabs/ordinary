// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use axum::extract::ConnectInfo;
use axum::http::{HeaderName, HeaderValue, Request, Version};
use axum::routing::get;
use futures_util::stream::StreamExt;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;
use tower::ServiceBuilder;
use tower_http::timeout::TimeoutLayer;
use tracing::{Instrument, Span};

use crate::metrics::tcp_metrics;
use crate::middleware::{ServiceKind, apply_common_middleware, check_if_none_match, get_etag_hash};
use crate::tcp::{
    ConnectionKind, Flow, ListenerProto, Sni, get_conn_span, get_handshake_and_deadline,
    get_listener_span, handle_stream_for_tcp_proxy, handle_stream_for_tower, handle_tls_handshake,
    tcp_accept,
};
use crate::{Fail, GMT_FORMAT, SERVER};
use axum::Router;
use axum::body::Body;
use axum::handler::Handler;
use axum::response::{IntoResponse, Response};
use base64::{Engine as B64Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use blake2::{
    Blake2b,
    digest::{Digest, consts::U32},
};
use bytes::Bytes;
use hashbrown::HashMap;
use http_body_util::Full;
use hyper::header::{AUTHORIZATION, COOKIE, FORWARDED, PROXY_AUTHORIZATION, SET_COOKIE};
use hyper::{HeaderMap, StatusCode, Uri, header};
use hyper_util::rt::TokioIo;
use ordinary_auth::oidc::reqwest::header::{
    CONTENT_ENCODING, CONTENT_TYPE, ETAG, EXPIRES, LAST_MODIFIED, VARY,
};
use ordinary_config::{HttpCache, RedactedHashAlg, TlsAlpn};
use rcgen::{CertifiedKey, generate_simple_self_signed};
use reqwest::redirect::Policy;
use rustls_acme::caches::DirCache;
use rustls_acme::rustls::ClientConfig;
use rustls_acme::rustls::crypto::aws_lc_rs;
use rustls_acme::{AcmeConfig, AcmeState, CertEventError, CertEventOk, EventError, EventOk};
use std::any::Any;
use std::fmt;
use std::fmt::{Debug, Display};
use std::fs::File;
use std::future::ready;
use std::io::{Error, Write};
use std::path::Path;
use std::sync::{Arc, LazyLock, OnceLock};
use time::UtcDateTime;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch::{Receiver, Sender};
use tokio_rustls::{
    rustls::ServerConfig,
    rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
};
use tracing::field::DisplayValue;
use url::Url;
use uuid::Uuid;
#[cfg(tracing_unstable)]
use valuable::{Mappable, Valuable, Value, Visit};

pub const X_REQUEST_ID: HeaderName = HeaderName::from_static("x-request-id");
pub const X_CORRELATION_ID: HeaderName = HeaderName::from_static("x-correlation-id");
pub const REPORTING_ENDPOINTS: HeaderName = HeaderName::from_static("reporting-endpoints");
pub const CROSS_ORIGIN_OPENER_POLICY: HeaderName =
    HeaderName::from_static("cross-origin-opener-policy");
pub const CROSS_ORIGIN_EMBEDDER_POLICY: HeaderName =
    HeaderName::from_static("cross-origin-embedder-policy");
pub const CROSS_ORIGIN_RESOURCE_POLICY: HeaderName =
    HeaderName::from_static("cross-origin-resource-policy");
pub const X_FORWARDED_FOR: HeaderName = HeaderName::from_static("x-forwarded-for");
pub const X_FORWARDED_HOST: HeaderName = HeaderName::from_static("x-forwarded-host");
pub const X_FORWARDED_PROTO: HeaderName = HeaderName::from_static("x-forwarded-proto");

type Blake2bVar = Blake2b<U32>;

#[derive(Clone, Debug)]
pub enum SecurityMode {
    Insecure,
    Secure,
}

pub struct WrappedRedactedHashingAlg(pub RedactedHashAlg);

impl WrappedRedactedHashingAlg {
    fn hash(&self, header_value: &str) -> String {
        match self.0 {
            RedactedHashAlg::Blake2 => {
                let mut hasher = Blake2bVar::new();

                hasher.update(header_value.as_bytes());
                let out = hasher.finalize();

                b64.encode(&out[0..6])
            }
            RedactedHashAlg::Blake3 => {
                b64.encode(&blake3::hash(header_value.as_bytes()).as_bytes()[0..6])
            }
            RedactedHashAlg::None => unreachable!(
                "made unreachable where the None wrapper for is lifted to wrap this enum"
            ),
        }
    }
}
pub struct HeadersDebug<'a>(
    pub &'a HeaderMap,
    pub Arc<Option<WrappedRedactedHashingAlg>>,
    /// `log_ips`
    pub bool,
);

#[cfg(tracing_unstable)]
impl Valuable for HeadersDebug<'_> {
    fn as_value(&self) -> Value<'_> {
        Value::Mappable(self)
    }

    fn visit(&self, visit: &mut dyn Visit) {
        let hide_ips = !self.2;

        for (k, v) in self.0 {
            if let Ok(v) = v.to_str() {
                // todo: see about preserving *some* cookie attrs.
                // todo:
                // todo: hide only the "for=0.0.0.0;" on the FORWARDED.
                if k == AUTHORIZATION
                    || k == PROXY_AUTHORIZATION
                    || k == COOKIE
                    || k == SET_COOKIE
                    || (hide_ips && (k == X_FORWARDED_FOR || k == FORWARDED))
                {
                    if let Some(hasher) = &*self.1 {
                        visit.visit_entry(k.as_str().as_value(), hasher.hash(v).as_value());
                    } else {
                        visit.visit_entry(k.as_str().as_value(), "REDACTED".as_value());
                    }
                } else {
                    visit.visit_entry(k.as_str().as_value(), v.as_value());
                }
            }
        }
    }
}

#[cfg(tracing_unstable)]
impl Mappable for HeadersDebug<'_> {
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.iter().size_hint()
    }
}

impl Debug for HeadersDebug<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use std::fmt::Write;

        let hide_ips = !self.2;

        f.write_char('{')?;

        let mut is_first = true;

        for (k, v) in self.0 {
            if let Ok(v) = v.to_str() {
                if is_first {
                    is_first = false;
                    f.write_char('"')?;
                } else {
                    f.write_str(",\"")?;
                }

                f.write_str(k.as_str())?;
                f.write_str("\":\"")?;

                // todo: see about preserving *some* cookie attrs.
                // todo:
                // todo: hide only the "for=0.0.0.0;" on the FORWARDED.
                if k == AUTHORIZATION
                    || k == PROXY_AUTHORIZATION
                    || k == COOKIE
                    || k == SET_COOKIE
                    || (hide_ips && (k == X_FORWARDED_FOR || k == FORWARDED))
                {
                    if let Some(hasher) = &*self.1 {
                        f.write_str(hasher.hash(v).as_str())?;
                    } else {
                        f.write_str("REDACTED")?;
                    }

                    f.write_char('"')?;
                } else {
                    f.write_str(v)?;
                    f.write_char('"')?;
                }
            }
        }

        f.write_char('}')
    }
}

#[must_use]
pub fn get_http_version_str(v: Version) -> &'static str {
    match v {
        Version::HTTP_09 => "0.9",
        Version::HTTP_10 => "1.0",
        Version::HTTP_11 => "1.1",
        Version::HTTP_2 => "2.0",
        Version::HTTP_3 => "3.0",
        _ => unreachable!(),
    }
}

#[must_use]
pub fn get_display_ip(log_ips: bool, req: &Request<Body>) -> Option<DisplayValue<IpAddr>> {
    log_ips
        .then(|| {
            req.extensions()
                .get::<ConnectInfo<SocketAddr>>()
                .map(|addr| tracing::field::display(get_mapped_ip_for_addr(&addr.0)))
        })
        .flatten()
}

#[must_use]
pub fn get_mapped_ip_for_addr(addr: &SocketAddr) -> IpAddr {
    let ip = addr.ip();

    if let IpAddr::V6(ipv6) = &ip
        && let Some(ipv4) = ipv6.to_ipv4_mapped()
    {
        IpAddr::V4(ipv4)
    } else {
        ip
    }
}

pub fn get_bearer_token_as_bytes(headers: &HeaderMap) -> Result<Vec<u8>, Fail> {
    if let Some(auth_header) = headers.get(AUTHORIZATION)
        && let Ok(str_val) = auth_header.to_str()
        && let Some(b64_token) = str_val.strip_prefix("Bearer ")
        && let Ok(token) = b64.decode(b64_token)
    {
        Ok(token)
    } else {
        Err(Fail::Unauthorized("failed to get token as bytes"))
    }
}

pub fn get_host_fwd<'a>(
    headers: &'a HeaderMap,
    uri: &'a Uri,
    sni: Option<&'a Sni>,
) -> Result<&'a str, Fail> {
    if let Some(forwarded_values) = headers.get(FORWARDED)
        && let Ok(forwarded_values_str) = forwarded_values.to_str()
        && let Some(first_value) = forwarded_values_str.split(',').next()
        && let Some(host) = first_value.split(';').find_map(|pair| {
            let (key, value) = pair.split_once('=')?;
            key.trim()
                .eq_ignore_ascii_case("host")
                .then(|| value.trim().trim_matches('"'))
        })
    {
        return Ok(host);
    }

    if let Some(host) = headers
        .get(X_FORWARDED_HOST)
        .and_then(|host| host.to_str().ok())
    {
        return Ok(host);
    }

    if let Some(host) = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok())
    {
        return Ok(host);
    }

    if let Some(sni) = sni {
        return Ok(sni.0.as_str());
    }

    if let Some(authority) = uri.authority() {
        return authority
            .as_str()
            .rsplit('@')
            .next()
            .ok_or(Fail::BadRequest("no host, authority, or SNI".into()));
    }

    Err(Fail::BadRequest("no host, authority, or SNI".into()))
}

pub struct LatencyDisplay(pub f64);

impl Display for LatencyDisplay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut t = self.0;

        for unit in ["ns", "µs", "ms", "s"] {
            if t < 10.0 {
                return write!(f, "{t:.2}{unit}");
            } else if t < 100.0 {
                return write!(f, "{t:.1}{unit}");
            } else if t < 1000.0 {
                return write!(f, "{t:.0}{unit}");
            }
            t /= 1000.0;
        }
        write!(f, "{:.0}s", t * 1000.0)
    }
}

pub fn response_for_panic(_: Box<dyn Any + Send + 'static>) -> Response<Full<Bytes>> {
    const TEXT_PLAIN: HeaderValue = HeaderValue::from_static("text/plain; charset=utf-8");

    let mut res = Response::new(Full::new(Bytes::from_static(b"500 Internal Server Error")));

    *res.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
    res.headers_mut().insert(CONTENT_TYPE, TEXT_PLAIN);

    res
}

pub fn rustls_server_config_from_paths(
    key: impl AsRef<Path>,
    cert: impl AsRef<Path>,
    alpn_protocols: &[TlsAlpn],
) -> anyhow::Result<Arc<ServerConfig>> {
    let key = PrivateKeyDer::from_pem_file(key)?;
    let certs = CertificateDer::pem_file_iter(cert)?.flatten().collect();

    let provider = Arc::new(aws_lc_rs::default_provider());

    let mut config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(certs, key)?;

    config.alpn_protocols = alpn_protocols
        .iter()
        .map(|ap| ap.to_bytes().to_vec())
        .collect::<Vec<_>>();

    Ok(Arc::new(config))
}

pub fn rustls_server_config_from_bytes(
    key: &[u8],
    cert: &[u8],
    alpn_protocols: &[TlsAlpn],
) -> anyhow::Result<Arc<ServerConfig>> {
    let key = PrivateKeyDer::from_pem_slice(key)?;
    let certs = CertificateDer::pem_slice_iter(cert).flatten().collect();

    let provider = Arc::new(aws_lc_rs::default_provider());

    let mut config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(certs, key)?;

    config.alpn_protocols = alpn_protocols
        .iter()
        .map(|ap| ap.to_bytes().to_vec())
        .collect::<Vec<_>>();

    Ok(Arc::new(config))
}

pub fn build_acme_tls<P>(
    cert_dir_path: P,
    directory: &Url,
    domains: &[String],
    contacts: Vec<String>,
    alpn_protocols: &[TlsAlpn],
) -> anyhow::Result<(AcmeState<Error>, Arc<ServerConfig>, Arc<ServerConfig>)>
where
    P: AsRef<Path>,
{
    use rustls_platform_verifier::BuilderVerifierExt;

    let cache_path = Path::new(cert_dir_path.as_ref()).join("cache");

    let provider = Arc::new(aws_lc_rs::default_provider());

    let client_config = Arc::new(
        ClientConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()?
            .with_platform_verifier()?
            .with_no_client_auth(),
    );

    let acme_state = AcmeConfig::new_with_client_config(domains, client_config)
        .contact(contacts)
        .cache_option(Some(DirCache::new(cache_path)))
        .directory(directory)
        .state();

    let challenge_rustls_config = acme_state.challenge_rustls_config();
    let mut default_rustls_config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_cert_resolver(acme_state.resolver());

    default_rustls_config.alpn_protocols = alpn_protocols
        .iter()
        .map(|ap| ap.to_bytes().to_vec())
        .collect::<Vec<_>>();

    Ok((
        acme_state,
        challenge_rustls_config,
        Arc::new(default_rustls_config),
    ))
}

/// writes crt.pem and key.pem to directory
pub fn generate_self_signed_loopback_certs(cert_dir_path: impl AsRef<Path>) -> anyhow::Result<()> {
    std::fs::create_dir_all(&cert_dir_path)?;

    let cert_path = cert_dir_path.as_ref().join("crt.pem");
    let key_path = cert_dir_path.as_ref().join("key.pem");

    if !cert_path.exists() || !key_path.exists() {
        let subject_alt_names = vec!["127.0.0.1".to_string()];

        let CertifiedKey { cert, signing_key } = match generate_simple_self_signed(
            subject_alt_names,
        ) {
            Ok(ck) => {
                tracing::info!("generated self-signed 127.0.0.1 cert");
                ck
            }
            Err(err) => {
                tracing::error!(file = %file!(), line = %line!(), "failed to generate self-signed 127.0.0.1 cert");
                return Err(err.into());
            }
        };

        let cert = cert.pem();
        let key = signing_key.serialize_pem();

        let mut cert_file = File::create(cert_path)?;
        let mut key_file = File::create(key_path)?;

        cert_file.write_all(cert.as_bytes())?;
        cert_file.flush()?;
        key_file.write_all(key.as_bytes())?;
        key_file.flush()?;
    }

    Ok(())
}

pub fn acme_task(
    span: &Span,
    domains: &Vec<String>,
    mut state: AcmeState<std::io::Error>,
    signal_tx: &Sender<()>,
    close_rx: &Receiver<()>,
    mut terminate_rx: Option<Receiver<bool>>,
) {
    let acme_span = span.in_scope(|| {
        #[cfg(tracing_unstable)]
        let tracing_domains = tracing::field::valuable(domains);
        #[cfg(not(tracing_unstable))]
        let tracing_domains = tracing::field::debug(domains);

        tracing::info_span!("acme", domains = tracing_domains)
    });

    let signal_tx = signal_tx.clone();
    let close_rx = close_rx.clone();

    tokio::spawn(async move {
        async {
            tracing::info!("ready");

            loop {
                let event = if let Some(terminate_rx) = terminate_rx.as_mut() {
                    tokio::select! {
                        state = state.next() => state,
                        () = signal_tx.closed() => {
                            tracing::warn!("not accepting new connections");
                            break;
                        },
                        _ = terminate_rx.changed() => {
                            tracing::warn!("not accepting new connections");
                            break;
                        }
                    }
                } else {
                    tokio::select! {
                        state = state.next() => state,
                        () = signal_tx.closed() => {
                            tracing::warn!("not accepting new connections");
                            break;
                        }
                    }
                };

                if let Some(event) = event {
                    match event {
                        Ok(evt) => match evt {
                            EventOk::Cert(cert_type, cert_event_ok) => {
                                match cert_event_ok {
                                    CertEventOk::DeployedNewCert => {
                                        tracing::info!(type = %cert_type, evt.deploy = %"new", "cert");
                                    }
                                    CertEventOk::CacheStore => {
                                        tracing::info!(type = %cert_type, evt.deploy = %"cached", "cert");
                                    }
                                    CertEventOk::DeployedCachedCert => {
                                        tracing::info!(type = %cert_type, evt.cache = %"stored", "cert");
                                    }
                                }
                            }
                            EventOk::AccountCacheStore => {
                                tracing::info!(evt.cache = %"stored", "account");
                            }
                        },
                        Err(err) => match err {
                            EventError::AccountCacheStore(err) => {
                                tracing::error!(%err, evt.cache = %"store", "account");
                            }
                            EventError::AccountCacheLoad(err) => {
                                tracing::error!(%err, evt.cache = %"load", "account");
                            }
                            EventError::Cert(cert_type, cert_event_error) => {
                                match cert_event_error {
                                    CertEventError::CacheStore(err) => {
                                        tracing::error!(%err, type = %cert_type, evt.cache = %"store", "cert");
                                    }
                                    CertEventError::CachedCertParse(err) => {
                                        tracing::error!(%err, type = %cert_type, evt.parse = %"cache", "cert");
                                    }
                                    CertEventError::NewCertParse(err) => {
                                        tracing::error!(%err, type = %cert_type, evt.parse = %"new", "cert");
                                    }
                                    CertEventError::CacheLoad(err) => {
                                        tracing::error!(%err, type = %cert_type, evt.cache = %"load", "cert");
                                    }
                                    CertEventError::Order(err) => {
                                        tracing::error!(%err, type = %cert_type, "order");
                                    }
                                }
                            }
                        },
                    }
                } else {
                    break;
                }
            }
        }
        .instrument(acme_span)
        .await;

        drop(close_rx);
    });
}

pub fn redirect_service<H, T, S>(
    span_clone: &Span,
    redacted_hash: Arc<Option<WrappedRedactedHashingAlg>>,
    log_headers: bool,
    log_ips: bool,
    handler: H,
    state: S,
    host_domain: Option<String>,
) -> Router
where
    H: Handler<T, S>,
    T: 'static,
    S: Clone + Send + Sync + 'static,
{
    let router = Router::new()
        .route("/healthz", get(|| async { StatusCode::OK }))
        .fallback(handler);

    apply_common_middleware(
        router,
        &state,
        Some(span_clone),
        None,
        log_headers,
        log_ips,
        redacted_hash,
        ServiceKind::Redirect,
        Some(host_domain.unwrap_or("redirect".to_owned())),
    )
    .layer(ServiceBuilder::new().layer(TimeoutLayer::with_status_code(
        StatusCode::REQUEST_TIMEOUT,
        Duration::from_secs(5),
    )))
}

pub static DATA_DIR: OnceLock<String> = OnceLock::new();

pub static NODE_ID: LazyLock<String> = LazyLock::new(|| {
    if let Some(data_dir) = DATA_DIR.get()
        && let Ok(node_id) = get_node_id(data_dir)
    {
        node_id
    } else {
        Uuid::new_v4().to_string()
    }
});

fn get_node_id(data_dir: &str) -> anyhow::Result<String> {
    let node_path = Path::new(data_dir).join("node");

    if !node_path.exists() {
        std::fs::create_dir_all(&node_path)?;
    }

    let node_id_path = node_path.join("id");

    if node_id_path.exists() {
        Ok(std::fs::read_to_string(node_id_path)?)
    } else {
        let uuid_string = Uuid::new_v4().to_string();

        let mut device_id_file = File::create(node_id_path)?;
        device_id_file.write_all(uuid_string.as_bytes())?;

        Ok(uuid_string)
    }
}

#[derive(Clone)]
pub enum Server {
    App {
        service: Router,
        acme_tls: Option<Arc<ServerConfig>>,
        server_tls: Option<Arc<ServerConfig>>,
        terminate_rx: Option<Receiver<bool>>,
    },
    HttpProxy {
        service: Router,
        acme_tls: Option<Arc<ServerConfig>>,
        server_tls: Option<Arc<ServerConfig>>,
        terminate_rx: Option<Receiver<bool>>,
    },
    TcpProxy {
        addr: SocketAddr,
        acme_tls: Option<Arc<ServerConfig>>,
        server_tls: Option<Arc<ServerConfig>>,
        terminate_rx: Option<Receiver<bool>>,
    },
}

pub trait Servers {
    fn server(
        &self,
        port: &u16,
        domain: &str,
    ) -> impl Future<Output = Option<Server>> + Send + Sync;

    fn port_fallback(&self, port: &u16) -> impl Future<Output = Option<Server>> + Send + Sync;

    fn info(&self) -> impl Future<Output = String> + Send + Sync;
}

struct InternalServers(Router);

impl Servers for InternalServers {
    fn server(&self, _: &u16, _: &str) -> impl Future<Output = Option<Server>> + Send + Sync {
        ready(Some(Server::App {
            service: self.0.clone(),
            acme_tls: None,
            server_tls: None,
            terminate_rx: None,
        }))
    }

    fn port_fallback(&self, _: &u16) -> impl Future<Output = Option<Server>> + Send + Sync {
        ready(Some(Server::App {
            service: self.0.clone(),
            acme_tls: None,
            server_tls: None,
            terminate_rx: None,
        }))
    }

    fn info(&self) -> impl Future<Output = String> + Send + Sync {
        ready(String::new())
    }
}

pub async fn start_insecure_service(
    listener: &TcpListener,
    log_ips: bool,
    signal_tx: &Sender<()>,
    close_rx: &Receiver<()>,
    listener_span: &Span,
    service: Router,
) -> anyhow::Result<()> {
    start_insecure_server(
        listener,
        log_ips,
        signal_tx,
        close_rx,
        listener_span,
        &Arc::new(InternalServers(service)),
        InsecureProto::Http,
    )
    .await
}

pub enum InsecureProto {
    Tcp,
    Http,
}

#[expect(clippy::too_many_lines)]
pub async fn start_insecure_server<S>(
    listener: &TcpListener,
    log_ips: bool,
    signal_tx: &Sender<()>,
    close_rx: &Receiver<()>,
    span: &Span,
    servers: &Arc<S>,
    proto: InsecureProto,
) -> anyhow::Result<()>
where
    S: Servers + Send + Sync + 'static,
{
    let local_addr = listener.local_addr()?;
    let port = local_addr.port();

    let is_http = matches!(proto, InsecureProto::Http);

    let listener_span = get_listener_span(
        span,
        &local_addr,
        &match proto {
            InsecureProto::Tcp => ListenerProto::Tcp,
            InsecureProto::Http => ListenerProto::Http,
        },
    );

    listener_span.in_scope(|| {
        tracing::info!("listening");
    });

    loop {
        let (mut stream, remote_addr) =
            match tcp_accept(listener, log_ips, signal_tx, &listener_span).await {
                Ok(res) => res,
                Err(flow) => match flow {
                    Flow::Break => break,
                    Flow::Continue => continue,
                },
            };

        let signal_tx = signal_tx.clone();
        let close_rx = close_rx.clone();

        let listener_span = listener_span.clone();

        let servers = servers.clone();

        tokio::spawn(async move {
            let (server, conn_span) = if is_http {
                // todo: determine a better timeout
                let deadline = tokio::time::Instant::now() + Duration::from_secs(3);

                let mut buf = [0; 2048];

                let (host_domain, host_port) =
                    match tokio::time::timeout_at(deadline, peek_host_header(&stream, &mut buf))
                        .await
                    {
                        Ok(Ok(res)) => res,
                        Ok(Err(err)) => {
                            let conn_span = get_conn_span(
                                log_ips,
                                &listener_span,
                                Some(&remote_addr),
                                None,
                                None,
                            );

                            conn_span.in_scope(|| {
                                tracing::warn!(%err, "failed to get host header");
                            });

                            return;
                        }
                        Err(_) => {
                            let conn_span = get_conn_span(
                                log_ips,
                                &listener_span,
                                Some(&remote_addr),
                                None,
                                None,
                            );

                            conn_span.in_scope(|| {
                                tracing::warn!("timeout");
                            });

                            return;
                        }
                    };

                let conn_span = get_conn_span(
                    log_ips,
                    &listener_span,
                    Some(&remote_addr),
                    None,
                    host_domain,
                );

                if let Some(host_port) = host_port
                    && host_port != port
                {
                    conn_span.in_scope(|| tracing::warn!("ports do not match"));
                    return;
                }

                if let Some(host) = host_domain {
                    if let Some(server) = servers.server(&port, host).await {
                        (server, conn_span)
                    } else if let Some(server) = servers.port_fallback(&port).await {
                        (server, conn_span)
                    } else {
                        conn_span.in_scope(|| tracing::warn!("no match"));
                        return;
                    }
                } else {
                    if let Some(server) = servers.port_fallback(&port).await {
                        (server, conn_span)
                    } else {
                        conn_span.in_scope(|| tracing::warn!("no host"));
                        return;
                    }
                }
            } else {
                let conn_span =
                    get_conn_span(log_ips, &listener_span, Some(&remote_addr), None, None);

                if let Some(server) = servers.port_fallback(&port).await {
                    (server, conn_span)
                } else {
                    conn_span.in_scope(|| tracing::warn!("no match"));
                    return;
                }
            };

            let conn_span_clone = conn_span.clone();

            let connections_gauge = tcp_metrics(port);

            scopeguard::defer!(
                connections_gauge.decrement(1.0);
            );

            async {
                tracing::info!("opened");

                match server {
                    Server::App {
                        service,
                        acme_tls,
                        server_tls,
                        mut terminate_rx,
                    }
                    | Server::HttpProxy {
                        service,
                        acme_tls,
                        server_tls,
                        mut terminate_rx,
                    } => {
                        if acme_tls.is_some() || server_tls.is_some() {
                            tracing::warn!("secure app being served from an insecure port");
                        }

                        handle_stream_for_tower(
                            port,
                            conn_span_clone,
                            None,
                            service,
                            remote_addr,
                            TokioIo::new(stream),
                            &signal_tx,
                            &close_rx,
                            terminate_rx.as_mut(),
                        )
                        .await;
                    }
                    Server::TcpProxy {
                        addr,
                        acme_tls,
                        server_tls,
                        mut terminate_rx,
                    } => {
                        if acme_tls.is_some() || server_tls.is_some() {
                            tracing::warn!("secure app being served from an insecure port");
                        }

                        handle_stream_for_tcp_proxy(
                            &mut stream,
                            addr,
                            &signal_tx,
                            &close_rx,
                            terminate_rx.as_mut(),
                        )
                        .await;
                    }
                }
            }
            .instrument(conn_span)
            .await;
        });
    }

    Ok(())
}

#[inline]
async fn peek_host_header<'a>(
    stream: &TcpStream,
    buf: &'a mut [u8],
) -> anyhow::Result<(Option<&'a str>, Option<u16>)> {
    let mut headers = [httparse::EMPTY_HEADER; 16];
    let mut req = httparse::Request::new(&mut headers);

    stream.peek(buf).await?;
    req.parse(&buf[..])?;

    let mut host = (None, None);

    for header in req.headers {
        if matches!(header.name, "Host" | "host")
            && let Ok(host_header) = str::from_utf8(header.value)
        {
            if let Some((domain, port)) = host_header.rsplit_once(':')
                && let Ok(port) = port.parse::<u16>()
            {
                host = (Some(domain), Some(port));
            } else {
                host = (Some(host_header), None);
            }

            break;
        }
    }

    Ok(host)
}

#[expect(clippy::too_many_lines)]
pub async fn start_tls_server<S>(
    listener: &TcpListener,
    log_ips: bool,
    signal_tx: &Sender<()>,
    close_rx: &Receiver<()>,
    span: &Span,
    servers: &Arc<S>,
) -> anyhow::Result<()>
where
    S: Servers + Send + Sync + 'static,
{
    let local_addr = listener.local_addr()?;
    let port = local_addr.port();

    let listener_span = get_listener_span(span, &local_addr, &ListenerProto::Tls);

    listener_span.in_scope(|| {
        tracing::info!("listening");
    });

    loop {
        let (stream, remote_addr) =
            match tcp_accept(listener, log_ips, signal_tx, &listener_span).await {
                Ok(res) => res,
                Err(flow) => match flow {
                    Flow::Break => break,
                    Flow::Continue => continue,
                },
            };

        let signal_tx = signal_tx.clone();
        let close_rx = close_rx.clone();

        let listener_span = listener_span.clone();

        let servers = servers.clone();

        tokio::spawn(async move {
            let Ok((deadline, start_handshake)) =
                get_handshake_and_deadline(log_ips, stream, &remote_addr, &listener_span).await
            else {
                return;
            };

            let client_hello = start_handshake.client_hello();

            let conn_span = get_conn_span(
                log_ips,
                &listener_span,
                Some(&remote_addr),
                Some(&client_hello),
                None,
            );

            let conn_span_clone = conn_span.clone();

            let server = if let Some(sni) = client_hello.server_name() {
                if let Some(server) = servers.server(&port, sni).await {
                    server
                } else {
                    conn_span.in_scope(|| tracing::warn!("no match"));
                    return;
                }
            } else {
                if let Some(server) = servers.port_fallback(&port).await {
                    server
                } else {
                    conn_span.in_scope(|| tracing::warn!("no sni"));
                    return;
                }
            };

            async {
                let (acme_tls, server_tls, mut terminate_rx, component) = match server {
                    Server::App {
                        service,
                        acme_tls,
                        server_tls,
                        terminate_rx,
                    }
                    | Server::HttpProxy {
                        service,
                        acme_tls,
                        server_tls,
                        terminate_rx,
                    } => (
                        acme_tls,
                        server_tls,
                        terminate_rx,
                        ConnectionKind::Http(service),
                    ),
                    Server::TcpProxy {
                        addr,
                        acme_tls,
                        server_tls,
                        terminate_rx,
                    } => (
                        acme_tls,
                        server_tls,
                        terminate_rx,
                        ConnectionKind::Tcp(addr),
                    ),
                };

                if let Some(server_tls) = server_tls {
                    handle_tls_handshake(
                        port,
                        conn_span_clone,
                        start_handshake,
                        component,
                        remote_addr,
                        acme_tls,
                        server_tls,
                        &signal_tx,
                        &close_rx,
                        terminate_rx.as_mut(),
                        deadline,
                    )
                    .await;
                } else {
                    tracing::error!(file = %file!(), line = %line!(), "TLS not configured for app on a secure port");
                }
            }
            .instrument(conn_span)
            .await;
        });
    }

    Ok(())
}

pub fn get_precompressed_router<T>(
    body: Bytes,
    path: &str,
    shared_last_modified: &HeaderValue,
    shared_last_modified_ts: i64,
    prebuilt_http_cache: &Arc<HttpCache>,
    content_type: HeaderValue,
    compression_map: &OnceLock<HashMap<String, Bytes>>,
) -> anyhow::Result<Router<T>>
where
    T: Clone + Send + Sync + 'static,
{
    let shared_last_modified_clone = shared_last_modified.clone();
    let prebuilt_http_cache_clone = prebuilt_http_cache.clone();
    let compression_map = compression_map.clone();

    let schema_etag_str = get_etag_hash(body.as_ref(), Some(prebuilt_http_cache));
    let schema_etag = HeaderValue::from_str(schema_etag_str.as_str())?;

    Ok(Router::new().route(
        path,
        get(move |headers: HeaderMap| async move {
            let mut header_map = HeaderMap::with_capacity(5);

            if let Some(expires_s) = prebuilt_http_cache_clone.expires {
                let future = UtcDateTime::now() + time::Duration::seconds(expires_s.cast_signed());

                if let Ok(formatted) = future.format(&GMT_FORMAT)
                    && let Ok(expires) = HeaderValue::from_str(formatted.as_str())
                {
                    header_map.insert(EXPIRES, expires);
                }
            }

            header_map.insert(
                VARY,
                HeaderValue::from_static(header::ACCEPT_ENCODING.as_str()),
            );
            header_map.insert(LAST_MODIFIED, shared_last_modified_clone);

            if let Some(etag) = check_if_none_match(&headers, &schema_etag_str)
                && let Ok(etag_header) = HeaderValue::from_str(etag)
            {
                header_map.insert(ETAG, etag_header);

                return (StatusCode::NOT_MODIFIED, header_map).into_response();
            }

            header_map.insert(ETAG, schema_etag);

            if let Some(if_modified_since) = headers.get(header::IF_MODIFIED_SINCE)
                && let Ok(if_modified_since_str) = if_modified_since.to_str()
                && let Ok(if_modified_since) =
                    UtcDateTime::parse(if_modified_since_str, &GMT_FORMAT)
                && if_modified_since.unix_timestamp() >= shared_last_modified_ts
            {
                return (StatusCode::NOT_MODIFIED, header_map).into_response();
            }

            header_map.insert(CONTENT_TYPE, content_type.clone());

            if let Some(compressions) = headers.get(header::ACCEPT_ENCODING)
                && let Ok(compressions_str) = compressions.to_str()
                && let Some(compression_str) =
                    compressions_str.split(',').collect::<Vec<_>>().first()
                && let Some(compression_map) = compression_map.get()
                && let Some(compressed) = compression_map.get(&compression_str.to_string())
                && let Ok(compression_header) = HeaderValue::from_str(compression_str)
            {
                header_map.insert(CONTENT_ENCODING, compression_header);
                return (StatusCode::OK, header_map, compressed.clone()).into_response();
            }

            (StatusCode::OK, header_map, body).into_response()
        }),
    ))
}

pub fn get_no_decompression_reqwest_client() -> anyhow::Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .use_rustls_tls()
        .no_brotli()
        .no_deflate()
        .no_gzip()
        .no_zstd()
        .redirect(Policy::none())
        .user_agent(SERVER)
        .build()?)
}
