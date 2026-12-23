// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

pub mod assets;
pub mod cors;
pub mod functions;
pub mod middleware;
mod ops;
mod proxy;
mod redirects;
pub mod start;

use hashbrown::HashMap;
use ordinary_config::{
    CompressionAlgorithm, HttpCache, HttpEtag, HttpEtagAlgorithm, HttpHandlerConfig,
    OrdinaryHostConfig, OrdinaryHostLimits, RedirectMethod, STANDARD_HTTP_PORT,
    STANDARD_HTTPS_PORT,
};
use std::future::ready;

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderName, Request, StatusCode};
use axum::http::{HeaderValue, Uri};
use axum::response::IntoResponse;
use axum::response::Response;
use axum::routing::{get, post};
use std::net::SocketAddr;
use std::path::Path;
use std::str::FromStr;
use std::sync::{Arc, OnceLock};

use bytes::Bytes;
use ordinary_auth::OrdinaryAuth;

use axum::http::header::CONTENT_TYPE;
use ordinary_storage::{AssetsMetadata, OrdinaryStorage, UpdateError};

use ordinary_config::OrdinaryAppConfig;
use ordinary_function::OrdinaryFunction;

use tower::ServiceBuilder;
use tracing::{Instrument, Span};

use crate::server::assets::get_asset_to_res;
use anyhow::bail;
use async_compression::Level;
use axum::middleware::Next;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use blake2::digest::{FixedOutput, KeyInit, Mac};
use getrandom::SysRng;
use hyper::header::CACHE_CONTROL;
use hyper::{HeaderMap, Method, header};
use metrics_exporter_prometheus::PrometheusHandle;
use mime::Mime;
use ordinary_builtins::{APP_V1_JS, APP_V1_JS_PX, IMG_PX, V1_WASM};
use ordinary_extension::OrdinaryExtension;
use ordinary_server_utils::Servers as UtilsServers;
use ordinary_server_utils::compression::{get_compressed, get_compressed_all};
use ordinary_server_utils::middleware::{ServiceKind, apply_common_middleware, get_etag_hash};
use ordinary_server_utils::tcp::Sni;
use ordinary_server_utils::tls::get_tls_components;
use ordinary_server_utils::{
    Fail, GMT_FORMAT, REPORTING_ENDPOINTS, WrappedRedactedHashingAlg, events, get_host_fwd,
    get_no_decompression_reqwest_client, reports,
};
use ordinary_server_utils::{dns, get_precompressed_router};
use parking_lot::RwLock;
use rand_chacha::rand_core::{Rng, SeedableRng};
use rustc_hash::FxHashMap;
use rustls_acme::AcmeState;
use time::UtcDateTime;
use tokio::sync::watch::{Receiver, Sender};
use tokio_rustls::rustls::ServerConfig;
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::validate_request::ValidateRequestHeaderLayer;
use uuid::Uuid;

pub(crate) type OrdinaryAppRouter = Router<Arc<OrdinaryAppServerState>>;

static V1_JS_COMPRESSION: OnceLock<HashMap<String, Bytes>> = OnceLock::new();
static V1_JS_PX_COMPRESSION: OnceLock<HashMap<String, Bytes>> = OnceLock::new();
static V1_WASM_COMPRESSION: OnceLock<HashMap<String, Bytes>> = OnceLock::new();

#[derive(Clone)]
pub enum Server {
    App {
        service: Arc<Router>,
        acme_tls: Option<Arc<ServerConfig>>,
        server_tls: Option<Arc<ServerConfig>>,
    },
    HttpProxy {
        service: Arc<Router>,
        acme_tls: Option<Arc<ServerConfig>>,
        server_tls: Option<Arc<ServerConfig>>,
    },
    TcpProxy {
        addr: SocketAddr,
        acme_tls: Option<Arc<ServerConfig>>,
        server_tls: Option<Arc<ServerConfig>>,
    },
}

impl Server {
    fn is_tls(&self) -> bool {
        match self {
            Server::App { server_tls, .. }
            | Server::HttpProxy { server_tls, .. }
            | Server::TcpProxy { server_tls, .. } => server_tls.is_some(),
        }
    }

    fn is_tcp_proxy(&self) -> bool {
        matches!(self, Server::TcpProxy { .. })
    }
}

impl Server {
    #[inline]
    fn to_server_utils(&self) -> ordinary_server_utils::Server {
        match self {
            Server::App {
                service,
                acme_tls,
                server_tls,
            } => ordinary_server_utils::Server::App {
                service: (**service).clone(),
                acme_tls: acme_tls.clone(),
                server_tls: server_tls.clone(),
                terminate_rx: None,
            },
            Server::HttpProxy {
                service,
                acme_tls,
                server_tls,
            } => ordinary_server_utils::Server::HttpProxy {
                service: (**service).clone(),
                acme_tls: acme_tls.clone(),
                server_tls: server_tls.clone(),
                terminate_rx: None,
            },
            Server::TcpProxy {
                addr,
                acme_tls,
                server_tls,
            } => ordinary_server_utils::Server::TcpProxy {
                addr: *addr,
                acme_tls: acme_tls.clone(),
                server_tls: server_tls.clone(),
                terminate_rx: None,
            },
        }
    }
}

pub type InnerServers = FxHashMap<u16, HashMap<String, Server>>;
pub struct Servers(InnerServers);

impl UtilsServers for Servers {
    fn server(
        &self,
        port: &u16,
        domain: &str,
    ) -> impl Future<Output = Option<ordinary_server_utils::Server>> + Send + Sync {
        let mut res = self.0.get(port);

        if res.is_none() {
            res = self.0.get(&0);
        }

        ready(
            res.and_then(|map| map.get(domain))
                .map(Server::to_server_utils),
        )
    }

    fn port_fallback(
        &self,
        port: &u16,
    ) -> impl Future<Output = Option<ordinary_server_utils::Server>> + Send + Sync {
        let mut res = self.0.get(port);

        if res.is_none() {
            res = self.0.get(&0);
        }

        ready(
            // todo: make fallback selection configurable
            res.and_then(|map| map.iter().next())
                .map(|(_, server)| server.to_server_utils()),
        )
    }

    fn info(&self) -> impl Future<Output = String> + Send + Sync {
        use std::fmt::Write;

        let mut out = String::new();

        for (port, domains) in &self.0 {
            let _ = write!(&mut out, "[{port}:");

            for (domain, _) in domains {
                let _ = write!(&mut out, "{domain},");
            }

            out.push(']');
        }

        ready(out)
    }
}

impl Servers {
    fn insert(&mut self, port: u16, domains: &[String], server: &Server) {
        let incoming_server_is_tls = server.is_tls();

        if !incoming_server_is_tls && server.is_tcp_proxy() && self.0.contains_key(&port) {
            tracing::error!(file = %file!(), line = %line!(), "cannot have layer 4, non-TLS, TCP proxy on a shared port");
            return;
        }

        if let Some(map) = self.0.get_mut(&port) {
            for existing_server in map.values() {
                if existing_server.is_tls() != incoming_server_is_tls {
                    tracing::error!(file = %file!(), line = %line!(), "cannot have non-TLS and TLS servers running on the same port");
                    return;
                }
            }

            for domain in domains {
                map.insert(domain.to_owned(), server.clone());
            }
        } else {
            let mut map = HashMap::new();

            for domain in domains {
                map.insert(domain.to_owned(), server.clone());
            }

            self.0.insert(port, map);
        }
    }

    #[must_use]
    pub fn list(&self) -> &InnerServers {
        &self.0
    }
}

pub struct OrdinaryAppServer {
    pub config: Arc<OrdinaryAppConfig>,
    state: Arc<OrdinaryAppServerState>,
    limits: OrdinaryHostLimits,
    pub servers: Arc<Servers>,
    pub app_service: Arc<Router>,
    pub log_ips: bool,
    pub log_headers: bool,
}

#[derive(Clone)]
pub(crate) struct OrdinaryAppServerState {
    domain: String,

    schema: Option<String>,
    config: Arc<OrdinaryAppConfig>,

    metrics: Arc<RwLock<Option<PrometheusHandle>>>,

    auth: Arc<OrdinaryAuth>,
    storage: Arc<OrdinaryStorage>,
    function_route_map:
        HashMap<(Method, String), (Arc<OrdinaryFunction>, Option<HttpHandlerConfig>)>,
    extensions_map: Arc<HashMap<String, OrdinaryExtension>>,
    registration_function: Option<Arc<OrdinaryFunction>>,

    html_asset_csp: HeaderValue,
    html_asset_reporting_endpoints: (HeaderName, HeaderValue),

    secure_cookies: bool,

    is_killed: Arc<RwLock<bool>>,

    reqwest_client: reqwest::Client,

    redacted_hash: Arc<Option<WrappedRedactedHashingAlg>>,
    log_headers: bool,
    log_ips: bool,

    signal_tx: Arc<RwLock<Option<Sender<()>>>>,
    close_rx: Arc<RwLock<Option<Receiver<()>>>>,
    terminate_rx: Arc<RwLock<Option<Receiver<bool>>>>,
}

impl OrdinaryAppServer {
    #[must_use]
    pub fn get_is_killed(&self) -> bool {
        *self.state.is_killed.read()
    }

    pub fn set_killed(&self, val: bool) {
        let mut lock = self.state.is_killed.write();
        *lock = val;
    }

    #[must_use]
    pub fn get_extension(&self, name: &str) -> Option<&OrdinaryExtension> {
        self.state.extensions_map.get(name)
    }

    pub async fn verify_custom_domains(
        config: &OrdinaryAppConfig,
        host: Option<&str>,
    ) -> anyhow::Result<()> {
        let domain = &config.domain(host)?;

        let resolver = (config
            .http
            .as_ref()
            .and_then(|http_config| http_config.proxies.as_ref())
            .is_some()
            || config.cnames(host).is_some())
        .then_some(dns::resolver()?);

        if let Some(http_config) = &config.http
            && let Some(proxies) = &http_config.proxies
            && let Some(resolver) = &resolver
        {
            for proxy in proxies {
                if let Some(proxy_domain) = &proxy.domain {
                    let span = tracing::info_span!("lookup", proxy.domain = %proxy_domain);

                    async { dns::custom_domain_lookup(resolver, domain, proxy_domain).await? }
                        .instrument(span)
                        .await?;
                }
            }
        }

        if let Some(cnames) = &config.cnames(host)
            && let Some(resolver) = &resolver
        {
            for cname in cnames {
                let span = tracing::info_span!("lookup", %cname);

                async { dns::custom_domain_lookup(resolver, domain, cname).await? }
                    .instrument(span)
                    .await?;
            }
        }

        Ok(())
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        clippy::fn_params_excessive_bools,
        clippy::similar_names
    )]
    pub async fn new(
        mut app_config: OrdinaryAppConfig,
        host_config: &Arc<OrdinaryHostConfig>,
        app_path: impl AsRef<Path>,
        auth: Arc<OrdinaryAuth>,
        storage: Arc<OrdinaryStorage>,
        secure: bool,
        secure_cookies: bool,
        log_headers: bool,
        log_ips: bool,
        server_span: Option<Span>,
        app_span: Option<Span>,
        host_domain: Option<String>,
        override_https_port: Option<u16>,
        override_http_port: Option<u16>,
        cert_dir_path: impl AsRef<Path>,
    ) -> anyhow::Result<(
        OrdinaryAppServer,
        Vec<Option<(AcmeState<std::io::Error>, Vec<String>)>>,
    )> {
        let domain = app_config.domain(host_config.domain())?;

        let app_span = if let Some(app_span) = app_span {
            app_span
        } else if let Some(server_span) = server_span.clone() {
            server_span.in_scope(|| tracing::info_span!("app", %domain))
        } else {
            tracing::info_span!("app", %domain)
        };

        let host = app_config.host(Some(host_config.domain.as_str()));

        let primary_http_port = if secure {
            override_https_port.unwrap_or(app_config.https_port(host.as_deref()))
        } else {
            override_http_port.unwrap_or(app_config.http_port(host.as_deref()))
        };

        async {
            let redacted_hash = if let Some(logging) = &app_config.logging
                && let Some(server) = &logging.server
                && let Some(credentials) = &server.credentials
            {
                Arc::new(Some(WrappedRedactedHashingAlg(credentials.clone())))
            } else {
                Arc::new(None)
            };

            if let Some(assets) = &mut app_config.assets {
                // todo: pass in default assets cache control from Ordinary API
                assets.init("max-age=600")?;
            }

            let schema = if app_config.hide_schema == Some(true) {
                None
            } else {
                let mut config = app_config.clone();

                if config.hide_contacts != Some(false) {
                    config.contacts = None;
                }

                config.hide_contacts = None;
                config.storage_size = None;

                let mut schema_str = serde_json::to_string(&config)?;

                if let Some(secrets) = &config.secrets {
                    let mut salt = [0u8; 32];
                    let mut rng = rand_chacha::ChaCha20Rng::try_from_rng(&mut SysRng)?;

                    rng.fill_bytes(&mut salt[..]);

                    for name in secrets.keys() {
                        let hash: [u8; 32] = blake2::Blake2sMac256::new_from_slice(&salt[..])?
                            .chain_update(name.as_bytes())
                            .finalize_fixed()
                            .into();

                        schema_str = schema_str.replace(name, &b64.encode(&hash[0..9]));
                    }
                }

                Some(schema_str)
            };

            // todo: assess "fuel" config https://github.com/bytecodealliance/wasmtime/blob/c92e8adfe1786c8a936500e1fb573132dd85d957/examples/tokio/main.rs#L50
            let config = wasmtime::Config::new();
            let engine = wasmtime::Engine::new(&config)?;

            let model_ct = match &app_config.database {
                Some(i) => i.models.len(),
                None => 0,
            };

            let mut model_map = HashMap::with_capacity(model_ct);

            if let Some(database_config) = &app_config.database {
                for model in &database_config.models {
                    model_map.insert(model.name.clone(), model.clone());
                }
            }

            let reports_endpoint = if primary_http_port == STANDARD_HTTP_PORT
                || primary_http_port == STANDARD_HTTPS_PORT
            {
                format!(
                    "http{}://{}/.ordinary/reports",
                    if secure { "s" } else { "" },
                    domain
                )
            } else {
                format!(
                    "http{}://{}:{primary_http_port}/.ordinary/reports",
                    if secure { "s" } else { "" },
                    domain
                )
            };

            let reporting_endpoints =
                format!("csp=\"{reports_endpoint}/csp\", coep=\"{reports_endpoint}/coep\"");
            let reporting_endpoints = HeaderValue::from_str(reporting_endpoints.as_str())?;

            let app_config = Arc::new(app_config);

            let (function_route_map, registration_function, extensions_map) = functions::setup(
                &host_config.clone(),
                &app_config.clone(),
                app_path,
                secure,
                &auth,
                &storage,
                &engine,
                &mut model_map,
                log_headers,
                log_ips,
                redacted_hash.clone(),
                reporting_endpoints.clone(),
            )
            .await;

            let html_asset_csp =
                app_config
                    .assets
                    .as_ref()
                    .map_or("default-src 'self'".to_string(), |a| {
                        a.html_csp.clone().unwrap_or_default().build_string(
                            &app_config
                                .http
                                .as_ref()
                                .and_then(|http_config| {
                                    http_config
                                        .base_route_config
                                        .as_ref()
                                        .map(|drc| drc.csp.clone())
                                })
                                .flatten()
                                .unwrap_or_default(),
                            None,
                            None,
                            secure,
                            app_config.auth.is_some(),
                        )
                    });

            let is_killed = Arc::new(RwLock::new(false));

            let state = Arc::new(OrdinaryAppServerState {
                domain: domain.clone(),
                config: app_config.clone(),
                schema,
                auth,
                storage,
                function_route_map,
                registration_function,
                extensions_map,
                secure_cookies,
                html_asset_csp: HeaderValue::from_str(html_asset_csp.as_str())?,
                html_asset_reporting_endpoints: (REPORTING_ENDPOINTS, reporting_endpoints),
                is_killed: is_killed.clone(),
                reqwest_client: get_no_decompression_reqwest_client()?,
                redacted_hash: redacted_hash.clone(),
                log_headers,
                log_ips,
                metrics: Arc::new(RwLock::new(None)),
                signal_tx: Arc::new(RwLock::new(None)),
                close_rx: Arc::new(RwLock::new(None)),
                terminate_rx: Arc::new(RwLock::new(None)),
            });

            let mut router = Router::new();

            router = router.route(
                "/.ordinary/version",
                get(
                    |State(state): State<Arc<OrdinaryAppServerState>>| async move {
                        (
                            StatusCode::OK,
                            [(CONTENT_TYPE, mime::TEXT_PLAIN_UTF_8.as_ref())],
                            state.config.version.clone(),
                        )
                            .into_response()
                    },
                ),
            );

            let reports_router = reports::setup_routes("/.ordinary/reports");
            router = router.merge(reports_router);

            if let Some(events_router) =
                events::setup_routes(app_config.client_events.as_ref(), "/.ordinary/v1/events")
            {
                router = router.merge(events_router);
            }

            let prebuilt_http_cache = Arc::new(HttpCache {
                cache_control: None,
                expires: Some(60 * 60 * 3),
                etag: Some(HttpEtag {
                    alg: Some(HttpEtagAlgorithm::Foldhash),
                }),
                stored: None,
            });

            let shared_last_modified_date = UtcDateTime::now();
            let shared_last_modified_ts = shared_last_modified_date.unix_timestamp();

            let Ok(shared_last_modified) = shared_last_modified_date.format(&GMT_FORMAT) else {
                bail!("failed to format last_modified");
            };

            let Ok(shared_last_modified) = HeaderValue::from_str(&shared_last_modified) else {
                bail!("failed to get header value for last_modified");
            };

            let schema = if state.config.hide_schema != Some(true)
                && let Some(schema) = &state.schema
            {
                schema.clone()
            } else {
                let schema = OrdinaryAppConfig {
                    version: state.config.version.clone(),
                    ..Default::default()
                };

                simd_json::to_string(&schema)?
            };

            let compression_map = get_compressed_all(schema.as_bytes()).await;
            let schema_router = get_precompressed_router(
                Bytes::copy_from_slice(schema.as_bytes()),
                "/.ordinary/schema",
                &shared_last_modified,
                shared_last_modified_ts,
                &prebuilt_http_cache,
                HeaderValue::from_static(mime::APPLICATION_JSON.as_ref()),
                &OnceLock::from(compression_map),
            )?;

            if V1_JS_COMPRESSION.get().is_none() {
                let compression_map = get_compressed_all(APP_V1_JS.as_bytes()).await;
                let _ = V1_JS_COMPRESSION.set(compression_map);
            }

            let v1_js_router = get_precompressed_router(
                Bytes::copy_from_slice(APP_V1_JS.as_bytes()),
                "/.ordinary/v1/js",
                &shared_last_modified,
                shared_last_modified_ts,
                &prebuilt_http_cache,
                HeaderValue::from_static(mime::TEXT_JAVASCRIPT.as_ref()),
                &V1_JS_COMPRESSION,
            )?;

            if V1_JS_PX_COMPRESSION.get().is_none() {
                let compression_map = get_compressed_all(APP_V1_JS_PX.as_bytes()).await;
                let _ = V1_JS_PX_COMPRESSION.set(compression_map);
            }

            let v1_js_px_router = get_precompressed_router(
                Bytes::copy_from_slice(APP_V1_JS_PX.as_bytes()),
                "/.ordinary/v1/js/px",
                &shared_last_modified,
                shared_last_modified_ts,
                &prebuilt_http_cache,
                HeaderValue::from_static(mime::TEXT_JAVASCRIPT.as_ref()),
                &V1_JS_PX_COMPRESSION,
            )?;

            let shared_last_modified_clone = shared_last_modified.clone();

            router = router
                .merge(v1_js_router)
                .merge(v1_js_px_router)
                .merge(schema_router)
                .route(
                    "/.ordinary/v1/img/px",
                    get(|| async {
                        (
                            StatusCode::OK,
                            [(
                                CONTENT_TYPE,
                                HeaderValue::from_static(mime::IMAGE_PNG.as_ref()),
                            )],
                            IMG_PX,
                        )
                    })
                    .route_layer(
                        ServiceBuilder::new()
                            .layer(axum::middleware::from_fn(
                                move |req_headers: HeaderMap,
                                      request: axum::extract::Request,
                                      next: Next| {
                                    ordinary_server_utils::middleware::http_cache_middleware(
                                        shared_last_modified_date,
                                        shared_last_modified_clone.clone(),
                                        req_headers,
                                        request,
                                        next,
                                    )
                                },
                            ))
                            .layer(SetResponseHeaderLayer::if_not_present(
                                CACHE_CONTROL,
                                HeaderValue::from_static("no-cache"),
                            )),
                    ),
                );

            if state.config.auth.is_some() {
                if V1_WASM_COMPRESSION.get().is_none() {
                    let compression_map = get_compressed_all(V1_WASM).await;
                    let _ = V1_WASM_COMPRESSION.set(compression_map);
                }

                let v1_wasm_router = get_precompressed_router(
                    Bytes::copy_from_slice(V1_WASM),
                    "/.ordinary/v1/wasm",
                    &shared_last_modified,
                    shared_last_modified_ts,
                    &prebuilt_http_cache,
                    HeaderValue::from_static("application/wasm"),
                    &V1_WASM_COMPRESSION,
                )?;

                router = router.merge(v1_wasm_router);
            }

            if state.config.auth.is_some() {
                router = router
                    // token
                    .route("/.ordinary/v1/accounts/access", get(ops::token::access))
                    // auth
                    .route(
                        "/.ordinary/v1/accounts/registration/start",
                        post(ops::registration::start),
                    )
                    .route(
                        "/.ordinary/v1/accounts/registration/finish",
                        post(ops::registration::finish),
                    )
                    .route(
                        "/.ordinary/v1/accounts/login/start",
                        post(ops::login::start),
                    )
                    .route(
                        "/.ordinary/v1/accounts/login/finish",
                        post(ops::login::finish),
                    )
                    // for javascript-only
                    .route(
                        "/.ordinary/v1/accounts/registration/js",
                        post(ops::registration::hash_only),
                    )
                    .route(
                        "/.ordinary/v1/accounts/login/js",
                        post(ops::login::hash_only),
                    )
                    // reset password
                    .route(
                        "/.ordinary/v1/accounts/password/reset/login/start",
                        post(ops::password::reset_login_start),
                    )
                    .route(
                        "/.ordinary/v1/accounts/password/reset/login/finish",
                        post(ops::password::reset_login_finish),
                    )
                    .route(
                        "/.ordinary/v1/accounts/password/reset/registration/start",
                        post(ops::password::reset_registration_start),
                    )
                    .route(
                        "/.ordinary/v1/accounts/password/reset/registration/finish",
                        post(ops::password::reset_registration_finish),
                    )
                    // forgot password
                    .route(
                        "/.ordinary/v1/accounts/password/forgot/start",
                        post(ops::password::forgot_start),
                    )
                    .route(
                        "/.ordinary/v1/accounts/password/forgot/finish",
                        post(ops::password::forgot_finish),
                    )
                    // reset totp mfa
                    .route(
                        "/.ordinary/v1/accounts/mfa/totp/reset/start",
                        post(ops::mfa::reset_totp_start),
                    )
                    .route(
                        "/.ordinary/v1/accounts/mfa/totp/reset/finish",
                        post(ops::mfa::reset_totp_finish),
                    )
                    // lost totp mfa
                    .route(
                        "/.ordinary/v1/accounts/mfa/totp/lost/start",
                        post(ops::mfa::lost_totp_start),
                    )
                    .route(
                        "/.ordinary/v1/accounts/mfa/totp/lost/finish",
                        post(ops::mfa::lost_totp_finish),
                    )
                    // delete account
                    .route(
                        "/.ordinary/v1/accounts/delete/start",
                        post(ops::account::delete_start),
                    )
                    .route(
                        "/.ordinary/v1/accounts/delete/finish",
                        post(ops::account::delete_finish),
                    )
                    // reset recovery codes
                    .route(
                        "/.ordinary/v1/accounts/recovery-codes/reset/start",
                        post(ops::recovery::reset_codes_start),
                    )
                    .route(
                        "/.ordinary/v1/accounts/recovery-codes/reset/finish",
                        post(ops::recovery::reset_codes_finish),
                    );

                if state.auth.config.cookies_enabled {
                    router = router
                        .route(
                            "/.ordinary/v1/accounts/registration/form",
                            post(ops::registration::form),
                        )
                        .route("/.ordinary/v1/accounts/login/form", post(ops::login::form))
                        .route(
                            "/.ordinary/v1/accounts/access/redirect",
                            get(ops::token::access_redirect),
                        )
                        .route(
                            "/.ordinary/v1/accounts/access/cookies",
                            get(ops::token::access_cookies),
                        );
                }
            }

            if let Some(redirect_router) = redirects::setup_routes(&app_config) {
                router = router.merge(redirect_router);
            }

            let (mut servers, proxy_router, mut acme_states) = proxy::setup_services(
                secure,
                log_headers,
                log_ips,
                server_span.as_ref(),
                &redacted_hash,
                &app_config,
                &state,
                host_domain.as_deref(),
                &cert_dir_path,
            )?;
            router = router.merge(proxy_router);

            let forwarded_by = format!("_{}", Uuid::new_v4());
            let forwarded_proto = format!("http{}", if secure { "s" } else { "" });

            if let Some(functions_router) = functions::setup_router(
                &app_config,
                &state,
                host_domain.as_deref(),
                &forwarded_by,
                &forwarded_proto,
            ) {
                router = router.merge(functions_router);
            }

            if let Some(assets_router) = assets::setup_router(
                &app_config,
                &state,
                host_domain.as_deref(),
                &forwarded_by,
                &forwarded_proto,
            ) {
                router = router.merge(assets_router);
            }

            router = router.fallback(
                |State(state): State<Arc<OrdinaryAppServerState>>, req: Request<_>| async move {
                    let headers = req.headers();

                    if let Some(error_config) = &state.config.error
                        && let Some(asset_name) = &error_config.asset
                    {
                        return get_asset_to_res(
                            state.clone(),
                            Some(asset_name.clone()),
                            headers,
                            true,
                        )
                        .await
                        .into_response();
                    }

                    (StatusCode::NOT_FOUND, "not found").into_response()
                },
            );

            let domain_clone = domain.clone();

            let mut service = apply_common_middleware(
                router,
                &state,
                server_span.as_ref(),
                Some(domain_clone.clone()),
                log_headers,
                log_ips,
                redacted_hash,
                ServiceKind::App,
                Some(host_domain.clone().unwrap_or(domain_clone)),
            );

            if let Some(http_config) = &app_config.http
                && let Some(redirects) = &http_config.redirects
                && let Some(host_redirects) = &redirects.host
            {
                let mut redirect_map = HashMap::new();

                for host_redirect in host_redirects {
                    redirect_map.insert(
                        host_redirect.from.clone(),
                        (host_redirect.to.clone(), host_redirect.method.clone()),
                    );
                }

                let redirect_map = Arc::new(redirect_map.clone());
                let redirect_map_clone = redirect_map.clone();

                service = service.layer(ServiceBuilder::new().layer(
                    ValidateRequestHeaderLayer::custom(
                        move |req: &mut Request<_>| -> Result<(), Response<_>> {
                            let uri = req.uri();
                            let sni = req.extensions().get::<Sni>();

                            if let Ok(host) = get_host_fwd(req.headers(), uri, sni) {
                                return match redirect_map_clone.get(host) {
                                    Some((to, method)) => {
                                        if let Ok(location) = Uri::builder()
                                            .scheme("https")
                                            .authority(to.clone())
                                            .path_and_query(
                                                uri.path_and_query().map_or("/", |pq| pq.as_str()),
                                            )
                                            .build()
                                        {
                                            match method {
                                                RedirectMethod::Permanent => Err((
                                                    StatusCode::PERMANENT_REDIRECT,
                                                    [(header::LOCATION, location.to_string())],
                                                )
                                                    .into_response()),
                                                RedirectMethod::Temporary => Err((
                                                    StatusCode::TEMPORARY_REDIRECT,
                                                    [(header::LOCATION, location.to_string())],
                                                )
                                                    .into_response()),
                                            }
                                        } else {
                                            Ok(())
                                        }
                                    }
                                    None => Ok(()),
                                };
                            }

                            Ok(())
                        },
                    ),
                ));
            }

            let is_killed_clone = is_killed.clone();

            service = service.layer(ServiceBuilder::new().layer(
                ValidateRequestHeaderLayer::custom(
                    move |_: &mut Request<_>| -> Result<(), Response<_>> {
                        let lock = is_killed_clone.read();

                        if *lock {
                            Err((
                                StatusCode::SERVICE_UNAVAILABLE,
                                [(CONTENT_TYPE, mime::TEXT_HTML_UTF_8.as_ref())],
                                "<h1>503 Service Unavailable</h1>",
                            )
                                .into_response())
                        } else {
                            Ok(())
                        }
                    },
                ),
            ));

            if secure {
                service = service.layer(SetResponseHeaderLayer::if_not_present(
                    header::STRICT_TRANSPORT_SECURITY,
                    HeaderValue::from_static("max-age=31536000"),
                ));
            }

            let service = Arc::new(service);

            let domains = app_config.all_domains(host_domain.as_deref());

            let app = if let Some(app_tls) = app_config.app_tls(host_domain.as_deref()) {
                let (server_tls, acme_tls, acme_state) = get_tls_components(
                    Some(&state.storage),
                    cert_dir_path,
                    &domains,
                    app_tls,
                    app_config.acme_contacts(),
                )?;

                acme_states.push(acme_state);

                Server::App {
                    service: service.clone(),
                    acme_tls,
                    server_tls: Some(server_tls),
                }
            } else {
                Server::App {
                    service: service.clone(),
                    acme_tls: None,
                    server_tls: None,
                }
            };

            servers.insert(primary_http_port, &domains, &app);

            Ok((
                OrdinaryAppServer {
                    config: app_config,
                    state,
                    limits: host_config.limits.clone(),
                    servers: Arc::new(servers),
                    app_service: service,
                    log_ips,
                    log_headers,
                },
                acme_states,
            ))
        }
        .instrument(app_span)
        .await
    }

    pub fn get_invite(
        &self,
        host_domain: &str,
        host_account: &str,
        custom_claims: Option<Bytes>,
    ) -> Result<Bytes, Fail> {
        Ok(self
            .state
            .auth
            .host_create_invite_token(host_domain, host_account, custom_claims)?)
    }

    pub fn list_accounts(&self) -> anyhow::Result<Bytes> {
        self.state.auth.list_accounts()
    }

    /// returns item UUID
    pub fn put_item(
        &self,
        model_idx: u8,
        body: &Bytes,
        uuid: Option<Uuid>,
    ) -> anyhow::Result<Bytes> {
        let uuid = {
            if let Some(uuid) = uuid {
                let mut txn = self.state.storage.write_txn()?;
                let uuid = {
                    let child_txn = txn.child_tx()?;

                    let uuid = uuid.into_bytes();

                    match self.state.storage.database.update(
                        model_idx,
                        uuid,
                        body.as_ref(),
                        Some(child_txn),
                    ) {
                        Ok(()) => uuid,
                        Err(err) => {
                            if let UpdateError::ItemNotFound = err {
                                let child_txn = txn.child_tx()?;

                                self.state.storage.database.insert(
                                    model_idx,
                                    body.as_ref(),
                                    Some(child_txn),
                                )?
                            } else {
                                tracing::error!(%err, file = %file!(), line = %line!());
                                bail!(err);
                            }
                        }
                    }
                };

                txn.commit()?;
                uuid
            } else {
                self.state
                    .storage
                    .database
                    .insert(model_idx, body.as_ref(), None)?
            }
        };

        Ok(Bytes::copy_from_slice(&uuid[..]))
    }

    pub fn list_items(&self, model_idx: u8, cursor: Option<&[u8]>) -> anyhow::Result<Bytes> {
        self.state.storage.database.list(model_idx, cursor)
    }

    pub fn put_secret(&self, name: &str, secret: &[u8]) -> anyhow::Result<()> {
        let storage_span = tracing::info_span!("storage");
        let span = storage_span.in_scope(|| tracing::info_span!("secrets"));

        span.in_scope(|| self.state.storage.secrets.put(name, secret))?;

        Ok(())
    }

    #[expect(clippy::too_many_lines)]
    pub async fn put_asset(&self, path: &str, content: &[u8]) -> anyhow::Result<()> {
        let storage_span = tracing::info_span!("storage");
        let span = storage_span.in_scope(|| tracing::info_span!("asset"));

        async {
            if let Some(assets_config) = &self.config.assets {
                let segments = path.split('/');

                for segment in segments {
                    let escaped_segment: String =
                        url::form_urlencoded::byte_serialize(segment.as_bytes()).collect();

                    if segment != escaped_segment {
                        bail!("path segment '{segment}' is not url safe");
                    }
                }

                let mut no_compress = false;

                let (mime, ext) = if let Some(ext_str) = path.split_once('.').map(|(_, ext)| ext) {
                    let mut ext_str = ext_str;

                    if self.limits.storage.assets.allowed_extensions.contains("*") {
                        ext_str = ext_str.rsplit_once('.').map_or(ext_str, |(_, ext)| ext);
                    } else {
                        loop {
                            if self
                                .limits
                                .storage
                                .assets
                                .allowed_extensions
                                .contains(ext_str)
                            {
                                break;
                            }

                            if let Some(ext) = ext_str.split_once('.').map(|(_, ext)| ext) {
                                ext_str = ext;
                            } else {
                                bail!("extension '.{ext_str}' is not allowed");
                            }
                        }
                    }

                    let mime = if let Some(ext_mime_map) = &assets_config.ext_mime_map
                        && let Some((mime_str, should_compress)) = ext_mime_map.get(ext_str)
                    {
                        no_compress = !should_compress;
                        Mime::from_str(mime_str)?
                    } else {
                        match ext_str {
                            "otf" => {
                                no_compress = true;
                                Mime::from_str("font/otf")?
                            }
                            "ttf" => {
                                no_compress = true;
                                Mime::from_str("font/ttf")?
                            }
                            "woff" => {
                                no_compress = true;
                                mime::FONT_WOFF
                            }
                            "woff2" => {
                                no_compress = true;
                                mime::FONT_WOFF2
                            }
                            "txt" => mime::TEXT_PLAIN_UTF_8,
                            "xml" => mime::TEXT_XML,
                            "html" => mime::TEXT_HTML_UTF_8,
                            "css" => mime::TEXT_CSS_UTF_8,
                            "csv" => mime::TEXT_CSV_UTF_8,
                            "js" => mime::TEXT_JAVASCRIPT,
                            "png" => {
                                no_compress = true;
                                mime::IMAGE_PNG
                            }
                            "apng" => {
                                no_compress = true;
                                Mime::from_str("image/apng")?
                            }
                            "gif" => {
                                no_compress = true;
                                mime::IMAGE_GIF
                            }
                            "svg" => mime::IMAGE_SVG,
                            "jpg" | "jpeg" => {
                                no_compress = true;
                                mime::IMAGE_JPEG
                            }
                            "bmp" => {
                                no_compress = true;
                                mime::IMAGE_BMP
                            }
                            "tif" | "tiff" => {
                                no_compress = true;
                                Mime::from_str("image/tiff")?
                            }
                            "webp" => {
                                no_compress = true;
                                Mime::from_str("image/webp")?
                            }
                            "avif" => {
                                no_compress = true;
                                Mime::from_str("image/avif")?
                            }
                            "ico" => {
                                no_compress = true;
                                Mime::from_str("image/vnd.microsoft.icon")?
                            }
                            "pdf" => {
                                no_compress = true; // todo: make configurable — lots of pdfs leverage internal compression
                                mime::APPLICATION_PDF
                            }
                            "json" => mime::APPLICATION_JSON,
                            "wasm" => Mime::from_str("application/wasm")?,
                            _ => mime::APPLICATION_OCTET_STREAM,
                        }
                    };

                    (mime, ext_str)
                } else {
                    (mime::APPLICATION_OCTET_STREAM, "")
                };

                if !no_compress && let Some(precompression) = &assets_config.internal_precompression
                {
                    for alg in precompression {
                        self.put_asset_with_compression(path, content, Some(alg), &mime)
                            .await?;
                    }
                }

                self.put_asset_with_compression(path, content, None, &mime)
                    .await?;

                tracing::info!(%path, %mime, %ext);

                Ok(())
            } else {
                bail!("no assets configured for this project")
            }
        }
        .instrument(span)
        .await
    }

    // todo: compress on client
    async fn put_asset_with_compression(
        &self,
        path: &str,
        content: &[u8],
        compression: Option<&CompressionAlgorithm>,
        mime: &Mime,
    ) -> anyhow::Result<()> {
        let mut asset_builder = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
        let mut asset_builder_vec = asset_builder.start_vector();

        asset_builder_vec.push(mime.as_ref());

        let mut etag = if let Some(config) = &self.config.assets
            && let Some(http_cache) = &config.http
        {
            get_etag_hash(content, Some(http_cache))
        } else {
            get_etag_hash(content, None)
        };

        let pre_compression_size = content.len();

        if let Some(compression) = compression {
            if let CompressionAlgorithm::All = compression {
                tracing::error!(file = %file!(), line = %line!(), "should not be able to hit 'CompressionAlgorithm::All'");
            }

            etag.push(compression.as_char());

            match compression {
                CompressionAlgorithm::All => {
                    bail!("should not be able to hit 'CompressionAlgorithm::All'");
                }
                CompressionAlgorithm::Zstd { level } => {
                    let result = get_compressed(
                        content,
                        compression.as_str(),
                        Some(Level::Precise(i32::from(*level))),
                    )
                    .await;
                    asset_builder_vec.push(flexbuffers::Blob(result.as_ref()));
                }
                _ => {
                    let result = get_compressed(content, compression.as_str(), None).await;
                    asset_builder_vec.push(flexbuffers::Blob(result.as_ref()));
                }
            }
        } else {
            asset_builder_vec.push(flexbuffers::Blob(content));
        }

        // ETag
        asset_builder_vec.push(etag.as_str());

        // Last-Modified
        asset_builder_vec.push(UtcDateTime::now().format(&GMT_FORMAT)?.as_str());

        asset_builder_vec.end_vector();

        self.state.storage.asset.put(
            path,
            asset_builder.view(),
            compression.map(|c| (c, pre_compression_size)),
        )?;

        Ok(())
    }

    pub fn assets_delete_all(&self, skip_list: &Vec<String>) -> anyhow::Result<()> {
        self.state.storage.asset.delete_all(skip_list)
    }

    pub fn assets_metadata(&self) -> anyhow::Result<AssetsMetadata> {
        self.state.storage.asset.metadata()
    }

    pub async fn set_function(&self, name: &str, bin: &[u8]) -> anyhow::Result<String> {
        let Some((function, _)) = self
            .state
            .function_route_map
            .get(&(Method::POST, name.to_owned()))
        else {
            bail!("no function idx");
        };

        let span = tracing::info_span!("fn", nm = %function.name);

        async { function.set(bin).await }.instrument(span).await?;

        Ok(function.name.clone())
    }
}
