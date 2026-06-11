// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

mod ops;

use futures_util::future::FutureExt;
use hashbrown::{HashMap, HashSet};
use ordinary_config::{
    CompressionAlgorithm, HttpCache, HttpCors, HttpCorsAllowHeaders, HttpCorsAllowMethods,
    HttpCorsAllowOrigin, HttpCorsExposeHeaders, HttpEtag, HttpEtagAlgorithm, OrdinaryApiLimits,
    RedirectMethod,
};

use async_compression::tokio::write::{
    BrotliEncoder, GzipEncoder, ZlibDecoder, ZlibEncoder, ZstdEncoder,
};
use tokio::io::AsyncWriteExt;

use axum::Extension;
use axum::Router;
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderName, Request, StatusCode};
use axum::http::{HeaderValue, Uri};
use axum::response::Response;
use axum::response::{IntoResponse, Redirect};
use axum::routing::{MethodRouter, any, delete, get, post, put};
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::Path;
use std::process;
use std::str::FromStr;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tokio::net::TcpStream;
use tokio_rustls::LazyConfigAcceptor;
use tokio_rustls::StartHandshake;
use tokio_rustls::server::TlsStream;
use tower::Layer;

use bytes::{Bytes, BytesMut};
use hyper::body::Incoming;
use hyper_util::rt::{TokioExecutor, TokioIo};
use ordinary_auth::Auth;
use ordinary_integration::Integration;

use axum::http::header::{CONTENT_TYPE, ETAG, EXPIRES, VARY};
use ordinary_storage::{ArtifactKind, CacheDependency, Storage};
use tokio::net::TcpListener;

use ordinary_action::{Action, Engine, PrivilegedComponents};
use ordinary_config::{ActionTrigger, HttpMethod, OrdinaryConfig};
use ordinary_template::{Template, TemplateResult};
use ordinary_types::{ContentObject, json_to_flexbuffer_vec};
use serde::{Deserialize, Serialize};

use tower::ServiceBuilder;
use tower_http::classify::ServerErrorsFailureClass;
use tower_http::compression::CompressionLayer;
use tower_http::decompression::RequestDecompressionLayer;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::trace::TraceLayer;
use tower_service::Service;
use tracing::{Instrument, Span};
use uuid::Uuid;

use rustls_acme::caches::DirCache;
use rustls_acme::{AcmeConfig, is_tls_alpn_challenge};
use tokio_rustls::rustls::crypto::ring;

use crate::server::ops::assets::get_asset_to_res;
use anyhow::{Error, bail};
use async_compression::Level;
use axum::body::Body;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use blake2::digest::{FixedOutput, Mac};
use getrandom::SysRng;
use hickory_resolver::TokioResolver;
use hyper::header::{CONTENT_ENCODING, LAST_MODIFIED};
use hyper::{HeaderMap, Method, Version, header};
use mime::Mime;
use ordinary_assets::{APP_V1_JS, APP_V1_WASM};
use ordinary_utils::compression::get_compressed;
use ordinary_utils::json::JsonValuable;
use ordinary_utils::middleware::{check_if_none_match, get_etag_hash, modify_etag_for_encoding};
use ordinary_utils::{
    GMT_FORMAT, HeadersDebug, LatencyDisplay, REQUEST_ID_HEADER, SERVER, WrappedRedactedHashingAlg,
    get_host, get_mapped_ip_for_addr, redirect_service, response_for_panic, rustls_server_config,
};
use parking_lot::RwLock;
use rand_chacha::rand_core::{Rng, SeedableRng};
use regex::Regex;
use reqwest::redirect::Policy;
use std::fmt::Debug;
use std::pin::pin;
use time::UtcDateTime;
use tokio::sync::watch;
use tokio::sync::watch::{Receiver, Sender};
use tokio::time::timeout;
use tokio_rustls::rustls::server::Acceptor;
use tokio_rustls::{TlsAcceptor, rustls::ServerConfig};
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::cors::{Any, CorsLayer};
use tower_http::propagate_header::PropagateHeaderLayer;
use tower_http::set_header::{SetRequestHeaderLayer, SetResponseHeaderLayer};
use tower_http::timeout::TimeoutLayer;
use tower_http::validate_request::ValidateRequestHeaderLayer;
use url::Url;

static V1_JS_COMPRESSION: OnceLock<HashMap<String, Bytes>> = OnceLock::new();
static V1_WASM_COMPRESSION: OnceLock<HashMap<String, Bytes>> = OnceLock::new();

#[derive(Serialize, Deserialize, Debug)]
struct ClientEvent {
    /// timestamp
    ts: String,
    /// timezone
    tz: String,
    /// log level
    #[serde(skip_serializing)]
    lvl: String,
    /// version
    v: String,
    /// correlation id
    cid: String,
    /// memory id
    mid: String,
    /// path
    p: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    /// query
    q: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    /// fragment
    f: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    /// flags
    flg: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    /// fields
    fld: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing)]
    /// message
    msg: String,
}

#[derive(PartialEq)]
pub enum ProvisionMode {
    Localhost,
    Staging,
    Production,
}

pub enum SecurityMode<T: AsRef<Path>> {
    Insecure,
    Secure(T, ProvisionMode),
}

pub struct OrdinaryAppServer {
    pub config: Arc<OrdinaryConfig>,
    state: Arc<OrdinaryAppServerState>,
    limits: OrdinaryApiLimits,
    pub service: Router,
    pub proxies: Arc<HashMap<String, (Router, Option<u16>)>>,
    pub log_ips: bool,
    pub log_headers: bool,
}

#[derive(Clone)]
struct OrdinaryAppServerState {
    schema: Option<String>,
    config: Arc<OrdinaryConfig>,

    auth: Arc<Auth>,
    storage: Arc<Storage>,
    templates: Vec<Template>,
    actions: Arc<Vec<Action>>,
    template_route_map: HashMap<String, usize>,
    action_route_map: HashMap<String, usize>,
    registration_actions: Vec<u8>,

    error_template_idx: Option<u8>,
    mfa_totp_template_idx: Option<u8>,

    html_asset_csp: HeaderValue,
    html_asset_reporting_endpoints: (HeaderName, HeaderValue),

    secure_cookies: bool,

    is_killed: Arc<RwLock<bool>>,

    reqwest_client: reqwest::Client,

    redacted_hash: Arc<Option<WrappedRedactedHashingAlg>>,
    log_headers: bool,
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

    pub async fn verify_custom_domains(config: &OrdinaryConfig) -> anyhow::Result<()> {
        let domain = &config.domain;

        if let Some(proxies) = &config.proxies {
            for proxy in proxies {
                if let Some(proxy_domain) = &proxy.domain {
                    let span = tracing::info_span!("lookup", proxy.domain = %proxy_domain);

                    async {
                        Self::custom_domain_dns_lookup(config, domain, proxy_domain, true).await?
                    }
                    .instrument(span)
                    .await?;
                }
            }
        }

        if let Some(cnames) = &config.cnames {
            for cname in cnames {
                let span = tracing::info_span!("lookup", %cname);

                async { Self::custom_domain_dns_lookup(config, domain, cname, false).await? }
                    .instrument(span)
                    .await?;
            }
        }

        Ok(())
    }

    async fn custom_domain_dns_lookup(
        config: &OrdinaryConfig,
        domain: &str,
        custom: &str,
        is_proxy: bool,
    ) -> Result<Result<(), Error>, Error> {
        let mut is_valid = false;

        let resolver = TokioResolver::builder_tokio()?.build()?;

        match resolver.txt_lookup(format!("{custom}.")).await {
            Ok(txt_records) => {
                'outer: for record in txt_records.answers() {
                    if let Some(txt_domain) = record.data.to_string().strip_prefix(if is_proxy {
                        "ordinary-proxy="
                    } else {
                        "ordinary="
                    }) {
                        for txt_domain in txt_domain.split(',') {
                            if txt_domain == domain {
                                is_valid = true;
                                break 'outer;
                            }
                        }
                    }
                }
            }
            Err(err) => {
                tracing::error!(%err, "no TXT");
                bail!(err);
            }
        }

        Ok(if is_valid {
            tracing::info!("valid");
            Ok(())
        } else {
            tracing::error!("invalid");
            bail!(
                "could not find DNS TXT record ordinary{}={} on {custom}. you may need to wait a bit or double check that it was configured properly.",
                if is_proxy { "-proxy" } else { "" },
                &config.domain
            );
        })
    }

    #[allow(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        clippy::fn_params_excessive_bools,
        clippy::needless_pass_by_value,
        clippy::result_large_err
    )]
    pub async fn new(
        mut config: OrdinaryConfig,
        limits: OrdinaryApiLimits,
        auth: Arc<Auth>,
        storage: Arc<Storage>,
        secure: bool,
        secure_cookies: bool,
        log_headers: bool,
        log_ips: bool,
        server_span: Option<Span>,
        app_span: Option<Span>,
        privileged_components: Option<PrivilegedComponents>,
        api_domain: Option<String>,
    ) -> anyhow::Result<OrdinaryAppServer> {
        let app_span = if let Some(app_span) = app_span {
            app_span
        } else if let Some(server_span) = server_span.clone() {
            server_span.in_scope(|| tracing::info_span!("app", domain = %config.domain))
        } else {
            tracing::info_span!("app", domain = %config.domain)
        };

        async {
            if let Some(assets) = &mut config.assets {
                // todo: pass in default assets cache control from Ordinary API
                assets.init("max-age=600")?;
            }

            let mut registration_actions = vec![];

            let schema = if config.hide_schema == Some(true) {
                None
            } else {
                let mut config = config.clone();

                if config.hide_contacts != Some(false) {
                    config.contacts = None;
                }

                config.hide_contacts = None;
                config.storage_size = None;
                config.port = None;
                config.redirect_port = None;

                let mut schema_str = serde_json::to_string(&config)?;

                if let Some(secrets) = &config.secrets {
                    let mut salt = [0u8; 32];
                    let mut rng = rand_chacha::ChaCha20Rng::try_from_rng(&mut SysRng)?;

                    rng.fill_bytes(&mut salt[..]);

                    for secret in secrets {
                        let hash: [u8; 32] = blake2::Blake2sMac256::new_from_slice(&salt[..])?
                            .chain_update(secret.name.as_bytes())
                            .finalize_fixed()
                            .into();

                        schema_str = schema_str.replace(&secret.name, &b64.encode(&hash[0..9]));
                    }
                }

                Some(schema_str)
            };

            let mut secrets = BTreeMap::new();

            if let Some(secret_configs) = &config.secrets {
                for secret in secret_configs {
                    secrets.insert(secret.name.clone(), secret);
                }
            }

            let mut integrations = Vec::with_capacity(match &config.integrations {
                Some(i) => i.len(),
                None => 0,
            });

            if let Some(mut integration_configs) = config.integrations.clone() {
                integration_configs.sort_by_key(|a| a.idx);

                for (i, config) in integration_configs.iter().enumerate() {
                    if i != config.idx as usize {
                        tracing::error!("gap in or duplicate integration indexes");
                    }

                    if let Ok(integration) =
                        Integration::new(config.clone(), storage.clone(), &secrets)
                    {
                        integrations.push(integration);
                    }
                }
            }

            let integrations = Arc::new(integrations);

            let engine = Engine::default();

            let action_ct = match &config.actions {
                Some(i) => i.len(),
                None => 0,
            };
            let template_ct = match &config.templates {
                Some(i) => i.len(),
                None => 0,
            };

            let mut actions = Vec::with_capacity(action_ct);
            let mut action_route_map = HashMap::with_capacity(action_ct);

            let mut templates = Vec::with_capacity(template_ct);
            let mut template_route_map = HashMap::with_capacity(template_ct);

            let model_ct = match &config.models {
                Some(i) => i.len(),
                None => 0,
            };
            let content_ct = match &config.content {
                Some(i) => i.definitions.len(),
                None => 0,
            };

            let mut model_map = HashMap::with_capacity(model_ct);
            let mut content_map = HashMap::with_capacity(content_ct);

            if let Some(models) = config.models.clone() {
                for model in models {
                    model_map.insert(model.name.clone(), model);
                }
            }

            if let Some(content) = &config.content {
                for content_def in content.definitions.clone() {
                    content_map.insert(content_def.name.clone(), content_def);
                }
            }

            if let Some(mut action_configs) = config.actions.clone() {
                action_configs.sort_by_key(|a| a.idx);

                actions = action_configs
                    .iter()
                    .enumerate()
                    .filter_map(|(i, action_config)| {
                        if i != action_config.idx as usize {
                            tracing::error!("gap in or duplicate action indexes");
                        }

                        let artifact_span = tracing::info_span!("artifact");

                        let src = artifact_span.in_scope(|| {
                            match storage
                                .artifact
                                .get(action_config.idx, ArtifactKind::Action)
                            {
                                Ok(val) => Some(val),
                                Err(err) => {
                                    tracing::warn!(
                                        "action '{}' not stored - {err}",
                                        action_config.name
                                    );
                                    None
                                }
                            }
                        });

                        Action::new(
                            src,
                            engine.clone(),
                            action_config.clone(),
                            auth.clone(),
                            storage.clone(),
                            integrations.clone(),
                            &model_map,
                            &content_map,
                            &config.actions,
                            privileged_components.clone(),
                        )
                            .ok()
                    })
                    .collect::<Vec<Action>>();

                for action in &actions {
                    for trigger in &action.config.triggered_by {
                        match trigger {
                            ActionTrigger::Registration => {
                                registration_actions.push(action.idx);
                            }
                            ActionTrigger::Json { route, method: _ }
                            | ActionTrigger::Form {
                                route,
                                method: _,
                                redirect: _,
                            } => {
                                action_route_map.insert(route.clone(), action.idx as usize);
                            }
                            _ => {}
                        }
                    }
                }
            }

            registration_actions.shrink_to_fit();

            let mut error_template_idx = None;
            let mut mfa_totp_template_idx = None;

            let mut globals_map = HashMap::new();

            if let Some(globals) = &config.globals {
                for global in globals {
                    globals_map.insert(global.name.clone(), global.clone());
                }
            }

            if let Some(mut template_configs) = config.templates.clone() {
                template_configs.sort_by_key(|a| a.idx);

                templates = template_configs
                    .iter()
                    .enumerate()
                    .filter_map(|(i, template_config)| {
                        if i != template_config.idx as usize {
                            tracing::error!("gap in or duplicate template indexes");
                        }

                        let artifact_span = tracing::info_span!("artifact");

                        let src = artifact_span.in_scope(|| {
                            match storage
                                .artifact
                                .get(template_config.idx, ArtifactKind::Template)
                            {
                                Ok(val) => Some(val),
                                Err(err) => {
                                    tracing::warn!(
                                        name = template_config.name,
                                        %err,
                                        "template not stored",
                                    );
                                    None
                                }
                            }
                        });

                        let mut globals =
                            flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
                        let mut globals_vec = globals.start_vector();

                        if let Some(template_globals) = &template_config.globals {
                            for template_global in template_globals {
                                if let Some(global) = globals_map.get(template_global)
                                    && let Err(err) = json_to_flexbuffer_vec(
                                    &global.kind,
                                    &global.value,
                                    &mut globals_vec,
                                )
                                {
                                    tracing::error!(%err);
                                }
                            }
                        }

                        globals_vec.end_vector();
                        let template_globals = Bytes::copy_from_slice(globals.view());

                        let mut fields =
                            flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
                        let mut fields_vec = fields.start_vector();

                        if let Some(template_fields) = &template_config.fields {
                            for field in template_fields {
                                if let Err(err) = json_to_flexbuffer_vec(
                                    &field.kind,
                                    &field.value,
                                    &mut fields_vec,
                                ) {
                                    tracing::error!(%err);
                                }
                            }
                        }

                        fields_vec.end_vector();
                        let template_fields = Bytes::copy_from_slice(fields.view());

                        Template::new(
                            &config.domain,
                            secure,
                            src,
                            template_config.clone(),
                            auth.clone(),
                            &model_map,
                            &content_map,
                            template_config
                                .globals
                                .is_some()
                                .then_some(template_globals),
                            template_config.fields.is_some().then_some(template_fields),
                            engine.clone(),
                            storage.clone(),
                        )
                            .ok()
                    })
                    .collect::<Vec<Template>>();

                for template in &templates {
                    if let Some(auth) = &config.auth
                        && let Some(totp_template) = &auth.mfa.totp.template
                        && &template.config.name == totp_template
                    {
                        mfa_totp_template_idx = Some(template.idx);
                    }

                    if let Some(error) = &config.error
                        && let Some(template_name) = &error.template
                        && &template.config.name == template_name
                    {
                        error_template_idx = Some(template.idx);
                    }

                    template_route_map.insert(template.config.route.clone(), template.idx as usize);

                    template.start_tasks();
                }
            }

            let redacted_hash = if let Some(logging) = &config.logging
                && let Some(server) = &logging.server
                && let Some(credentials) = &server.credentials
            {
                Arc::new(Some(WrappedRedactedHashingAlg(credentials.clone())))
            } else {
                Arc::new(None)
            };

            let redacted_hash_clone = redacted_hash.clone();

            let html_asset_csp =
                config
                    .assets
                    .as_ref()
                    .map_or("default-src 'self'".to_string(), |a| {
                        a.html_csp.clone().unwrap_or_default().build_string(
                            &config.csp.clone().unwrap_or_default(),
                            None,
                            None,
                            None,
                            secure,
                            config.has_ordinary_actions() || config.auth.is_some(),
                        )
                    });

            let reporting_endpoints = format!(
                "csp=\"http{}://{}/.ordinary/reports/csp\"",
                if secure { "s" } else { "" },
                config.domain,
            );

            let is_killed = Arc::new(RwLock::new(false));
            let config = Arc::new(config);

            let state = Arc::new(OrdinaryAppServerState {
                config: config.clone(),
                schema,
                auth,
                storage,
                templates,
                template_route_map,
                action_route_map,
                registration_actions,
                actions: Arc::new(actions),
                error_template_idx,
                mfa_totp_template_idx,
                secure_cookies,
                html_asset_csp: HeaderValue::from_str(html_asset_csp.as_str())?,
                html_asset_reporting_endpoints: (
                    HeaderName::from_static("reporting-endpoints"),
                    HeaderValue::from_str(reporting_endpoints.as_str())?,
                ),
                is_killed: is_killed.clone(),
                reqwest_client: reqwest::Client::builder()
                    .use_rustls_tls()
                    .no_brotli()
                    .no_deflate()
                    .no_gzip()
                    .no_zstd()
                    .redirect(Policy::none())
                    .build()?,
                redacted_hash: redacted_hash.clone(),
                log_headers,
            });

            let request_id_header = HeaderName::from_static(REQUEST_ID_HEADER);

            let mut router = Router::new();

            if config.client_events == Some(true) {
                router = router.route(
                    "/.ordinary/v1/events",
                    post(|body: Bytes| async move {
                        let mut decoder = ZlibDecoder::new(Vec::new());
                        if let Err(err) = decoder.write_all(body.as_ref()).await {
                            tracing::error!(%err);
                            return StatusCode::INTERNAL_SERVER_ERROR;
                        }
                        if let Err(err) = decoder.shutdown().await {
                            tracing::error!(%err);
                            return StatusCode::INTERNAL_SERVER_ERROR;
                        }

                        let mut events_slice = decoder.into_inner();

                        let events: Vec<ClientEvent> =
                            match simd_json::from_slice(&mut events_slice) {
                                Ok(parsed) => parsed,
                                Err(err) => {
                                    tracing::error!(%err);
                                    return StatusCode::INTERNAL_SERVER_ERROR;
                                }
                            };

                        let client_span = tracing::info_span!("client");

                        client_span.in_scope(|| {
                            for event in events {
                                #[cfg(tracing_unstable)]
                                {
                                    let level = event.lvl.as_str();
                                    let message = event.msg.as_str();

                                    if let Ok(value) = serde_json::to_value(&event) {
                                        let event = JsonValuable(value);

                                        match level {
                                            "TRACE" => tracing::trace!(
                                                evt = tracing::field::valuable(&event),
                                                "{message}"
                                            ),
                                            "DEBUG" => tracing::debug!(
                                                evt = tracing::field::valuable(&event),
                                                "{message}"
                                            ),
                                            "INFO" => {
                                                tracing::info!(
                                                    evt = tracing::field::valuable(&event),
                                                    "{message}"
                                                );
                                            }
                                            "WARN" => {
                                                tracing::warn!(
                                                    evt = tracing::field::valuable(&event),
                                                    "{message}"
                                                );
                                            }
                                            _ => tracing::error!(
                                                evt = tracing::field::valuable(&event),
                                                "{message}"
                                            ),
                                        }
                                    }
                                }

                                #[cfg(not(tracing_unstable))]
                                {
                                    match event.lvl.as_ref() {
                                        "TRACE" => tracing::trace!(evt = debug(&event)),
                                        "DEBUG" => tracing::debug!(evt = debug(&event)),
                                        "INFO" => tracing::info!(evt = debug(&event)),
                                        "WARN" => tracing::warn!(evt = debug(&event)),
                                        _ => tracing::error!(evt = debug(&event)),
                                    }
                                }
                            }
                        });

                        StatusCode::OK
                    }),
                );
            }

            router = router.route(
                "/.ordinary/reports/csp",
                post(|mut body: BytesMut| async move {
                    if let Ok(report) = simd_json::from_slice::<serde_json::Value>(body.as_mut()) {
                        let csp_span = tracing::info_span!("csp");

                        csp_span.in_scope(|| {
                            #[cfg(tracing_unstable)]
                            tracing::error!(
                                report = tracing::field::valuable(&JsonValuable(report))
                            );

                            #[cfg(not(tracing_unstable))]
                            tracing::error!(report = tracing::field::debug(&report));
                        });

                        StatusCode::OK
                    } else {
                        tracing::error!("failed to parse report");
                        StatusCode::UNSUPPORTED_MEDIA_TYPE
                    }
                }),
            );

            router = router.route(
                "/.ordinary/version",
                get(
                    |State(state): State<Arc<OrdinaryAppServerState>>| async move {
                        (
                            StatusCode::OK,
                            [("content-type", "text/plain")],
                            state.config.version.clone(),
                        )
                            .into_response()
                    }
                ),
            );

            let prebuilt_http_cache = Arc::new(HttpCache {
                cache_control: None,
                expires: Some(60 * 60 * 3),
                etag: Some(HttpEtag {
                    alg: Some(HttpEtagAlgorithm::AHash),
                }),
            });

            let shared_last_modified_date = UtcDateTime::now();
            let shared_last_modified_ts = shared_last_modified_date.unix_timestamp();

            let Ok(shared_last_modified) = shared_last_modified_date.format(&GMT_FORMAT) else {
                bail!("failed to format last_modified");
            };

            let Ok(shared_last_modified) = HeaderValue::from_str(&shared_last_modified) else {
                bail!("failed to get header value for last_modified");
            };

            if state.config.hide_schema != Some(true) && let Some(schema) = &state.schema {
                let schema = schema.to_owned();

                let shared_last_modified_clone = shared_last_modified.clone();
                let prebuilt_http_cache_clone = prebuilt_http_cache.clone();

                let schema_etag_str = get_etag_hash(schema.as_bytes(), Some(&prebuilt_http_cache));
                let schema_etag = HeaderValue::from_str(schema_etag_str.as_str())?;

                let mut compression_map = HashMap::with_capacity(4);

                for compression in ["gzip", "zstd", "br", "deflate"] {
                    compression_map.insert(compression.to_owned(), get_compressed(schema.as_bytes(), compression).await);
                }

                router = router.route(
                    "/.ordinary/schema",
                    get(
                        move |headers: HeaderMap| async move {
                            let mut header_map = HeaderMap::with_capacity(5);

                            if let Some(expires_s) = prebuilt_http_cache_clone.expires {
                                let future =
                                    UtcDateTime::now() + time::Duration::seconds(expires_s.cast_signed());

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
                                && let Ok(if_modified_since) = UtcDateTime::parse(if_modified_since_str, &GMT_FORMAT)
                                && if_modified_since.unix_timestamp() >= shared_last_modified_ts {
                                return (StatusCode::NOT_MODIFIED, header_map).into_response();
                            }

                            header_map.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

                            if let Some(compressions) = headers.get(header::ACCEPT_ENCODING)
                                && let Ok(compressions_str) = compressions.to_str()
                                && let Some(compression_str) = compressions_str.split(',').collect::<Vec<_>>().first()
                                && let Some(compressed) = compression_map.get(&compression_str.to_string())
                                && let Ok(compression_header) = HeaderValue::from_str(compression_str) {
                                header_map.insert(CONTENT_ENCODING, compression_header);
                                return (StatusCode::OK, header_map, compressed.clone()).into_response();
                            }

                            (StatusCode::OK, header_map, schema).into_response()
                        },
                    ).route_layer(SetResponseHeaderLayer::overriding(
                        ETAG,
                        modify_etag_for_encoding,
                    )).route_layer(
                        PropagateHeaderLayer::new(header::VIA)
                    ),
                );
            }

            let shared_last_modified_clone = shared_last_modified.clone();
            let prebuilt_http_cache_clone = prebuilt_http_cache.clone();

            let v1_js_etag_str = get_etag_hash(APP_V1_JS.as_bytes(), Some(&prebuilt_http_cache));
            let v1_js_etag = HeaderValue::from_str(v1_js_etag_str.as_str())?;

            if V1_JS_COMPRESSION.get().is_none() {
                let mut compression_map = HashMap::with_capacity(4);

                for compression in ["gzip", "zstd", "br", "deflate"] {
                    compression_map.insert(compression.to_owned(), get_compressed(APP_V1_JS.as_bytes(), compression).await);
                }

                let _ = V1_JS_COMPRESSION.set(compression_map);
            }

            router = router.route(
                "/.ordinary/v1/js",
                get(move |headers: HeaderMap| async move {
                    let mut header_map = HeaderMap::with_capacity(5);

                    if let Some(expires_s) = prebuilt_http_cache_clone.expires {
                        let future =
                            UtcDateTime::now() + time::Duration::seconds(expires_s.cast_signed());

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

                    if let Some(etag) = check_if_none_match(&headers, &v1_js_etag_str)
                        && let Ok(etag_header) = HeaderValue::from_str(etag)
                    {
                        header_map.insert(ETAG, etag_header);

                        return (StatusCode::NOT_MODIFIED, header_map).into_response();
                    }

                    header_map.insert(ETAG, v1_js_etag);

                    if let Some(if_modified_since) = headers.get(header::IF_MODIFIED_SINCE)
                        && let Ok(if_modified_since_str) = if_modified_since.to_str()
                        && let Ok(if_modified_since) = UtcDateTime::parse(if_modified_since_str, &GMT_FORMAT)
                        && if_modified_since.unix_timestamp() >= shared_last_modified_ts {
                        return (StatusCode::NOT_MODIFIED, header_map).into_response();
                    }

                    header_map.insert(CONTENT_TYPE, HeaderValue::from_static("text/javascript"));

                    if let Some(compressions) = headers.get(header::ACCEPT_ENCODING)
                        && let Ok(compressions_str) = compressions.to_str()
                        && let Some(compression_str) = compressions_str.split(',').collect::<Vec<_>>().first()
                        && let Some(compression_map) = V1_JS_COMPRESSION.get()
                        && let Some(compressed) = compression_map.get(&compression_str.to_string())
                        && let Ok(compression_header) = HeaderValue::from_str(compression_str) {
                        header_map.insert(CONTENT_ENCODING, compression_header);
                        return (StatusCode::OK, header_map, compressed.clone()).into_response();
                    }

                    (StatusCode::OK, header_map, APP_V1_JS).into_response()
                }).route_layer(SetResponseHeaderLayer::overriding(
                    ETAG,
                    modify_etag_for_encoding,
                )).route_layer(
                    PropagateHeaderLayer::new(header::VIA)
                ),
            );


            if state.config.auth.is_some() || state.config.has_ordinary_actions() {
                let v1_wasm_etag_str = get_etag_hash(APP_V1_WASM, Some(&prebuilt_http_cache));
                let v1_wasm_etag = HeaderValue::from_str(v1_wasm_etag_str.as_str())?;

                if V1_WASM_COMPRESSION.get().is_none() {
                    let mut compression_map = HashMap::with_capacity(4);

                    for compression in ["gzip", "zstd", "br", "deflate"] {
                        compression_map.insert(compression.to_owned(), get_compressed(APP_V1_WASM, compression).await);
                    }

                    let _ = V1_WASM_COMPRESSION.set(compression_map);
                }

                router = router.route(
                    "/.ordinary/v1/wasm",
                    get(move |headers: HeaderMap| async move {
                        let mut header_map = HeaderMap::with_capacity(6);

                        if let Some(expires_s) = prebuilt_http_cache.expires {
                            let future =
                                UtcDateTime::now() + time::Duration::seconds(expires_s.cast_signed());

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
                        header_map.insert(LAST_MODIFIED, shared_last_modified);

                        if let Some(etag) = check_if_none_match(&headers, &v1_wasm_etag_str)
                            && let Ok(etag_header) = HeaderValue::from_str(etag)
                        {
                            header_map.insert(ETAG, etag_header);

                            return (StatusCode::NOT_MODIFIED, header_map).into_response();
                        }

                        header_map.insert(ETAG, v1_wasm_etag);

                        if let Some(if_modified_since) = headers.get(header::IF_MODIFIED_SINCE)
                            && let Ok(if_modified_since_str) = if_modified_since.to_str()
                            && let Ok(if_modified_since) = UtcDateTime::parse(if_modified_since_str, &GMT_FORMAT)
                            && if_modified_since.unix_timestamp() >= shared_last_modified_ts {
                            return (StatusCode::NOT_MODIFIED, header_map).into_response();
                        }

                        header_map.insert(CONTENT_TYPE, HeaderValue::from_static("application/wasm"));

                        if let Some(compressions) = headers.get(header::ACCEPT_ENCODING)
                            && let Ok(compressions_str) = compressions.to_str()
                            && let Some(compression_str) = compressions_str.split(',').collect::<Vec<_>>().first()
                            && let Some(compression_map) = V1_WASM_COMPRESSION.get()
                            && let Some(compressed) = compression_map.get(&compression_str.to_string())
                            && let Ok(compression_header) = HeaderValue::from_str(compression_str) {
                            header_map.insert(CONTENT_ENCODING, compression_header);
                            return (StatusCode::OK, header_map, compressed.clone()).into_response();
                        }

                        (StatusCode::OK, header_map, APP_V1_WASM).into_response()
                    }).route_layer(SetResponseHeaderLayer::overriding(
                        ETAG,
                        modify_etag_for_encoding,
                    )).route_layer(
                        PropagateHeaderLayer::new(header::VIA)
                    ),
                );
            }

            if state.config.auth.is_some() {
                router = router // token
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
                    .route("/.ordinary/v1/accounts/login/start", post(ops::login::start))
                    .route("/.ordinary/v1/accounts/login/finish", post(ops::login::finish))
                    // for javascript-only
                    .route(
                        "/.ordinary/v1/accounts/registration/js",
                        post(ops::registration::hash_only),
                    )
                    .route("/.ordinary/v1/accounts/login/js", post(ops::login::hash_only))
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
                    .route("/.ordinary/v1/accounts/delete/start", post(ops::account::delete_start))
                    .route("/.ordinary/v1/accounts/delete/finish", post(ops::account::delete_finish))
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
                        .route("/.ordinary/v1/accounts/registration/form", post(ops::registration::form))
                        .route("/.ordinary/v1/accounts/login/form", post(ops::login::form))
                        .route(
                            "/.ordinary/v1/accounts/access/redirect",
                            get(ops::token::access_redirect),
                        )
                        .route("/.ordinary/v1/accounts/access/cookies", get(ops::token::access_cookies));
                }
            }

            if let Some(redirects) = &config.redirects
                && let Some(route_redirects) = &redirects.route
            {
                for route_redirect in route_redirects {
                    let re_rule = route_redirect.rule.0.clone();
                    let replace_all_rule = route_redirect.rule.1.clone();

                    let method = route_redirect.method.clone();

                    match Regex::new(re_rule.as_str()) {
                        Ok(re) => {
                            router = router.route(
                                &route_redirect.condition,
                                get(async move |req: axum::extract::Request| {
                                    let path = req.uri().path();
                                    let redirect_path =
                                        re.replace_all(path, replace_all_rule.as_str());

                                    match method {
                                        RedirectMethod::Permanent => {
                                            Redirect::permanent(&redirect_path)
                                        }
                                        RedirectMethod::Temporary => {
                                            Redirect::temporary(&redirect_path)
                                        }
                                    }
                                }),
                            );
                        }
                        Err(err) => {
                            tracing::error!(%err);
                        }
                    }
                }
            }

            let mut proxy_services = HashMap::with_capacity(config.proxies.as_ref().map(Vec::len).unwrap_or_default());

            if let Some(proxies) = &config.proxies {
                for proxy in proxies {
                    let forwarded_by = format!("_{}", Uuid::now_v7());
                    let forwarded_proto = format!("http{}", if secure {
                        "s"
                    } else {
                        ""
                    });

                    let parsed_target = Url::parse(&proxy.target)?;
                    let target_base_has_no_path = parsed_target.path() == "/";

                    let target_base = proxy.target.clone();

                    let target_base_without_trailing_slash = match proxy.target.strip_suffix("/") {
                        Some(t) => t.to_string(),
                        None => proxy.target.clone(),
                    };

                    let target_base_without_trailing_slash_clone = target_base_without_trailing_slash.clone();

                    if let Some(route) = &proxy.path {
                        let proxy_domain = config.domain.clone();
                        let proxy_domain_clone = proxy_domain.clone();
                        let forwarded_by_clone = forwarded_by.clone();
                        let forwarded_proto_clone = forwarded_proto.clone();


                        router = router.route(route, any(async move |State(state): State<Arc<OrdinaryAppServerState>>, axum::extract::Path(path): axum::extract::Path<String>, req: axum::extract::Request| {
                            let uri = req.uri();

                            let query = uri.query();

                            let uri = match query {
                                Some(q) => format!("{target_base_without_trailing_slash}/{path}{q}"),
                                None => format!("{target_base_without_trailing_slash}/{path}"),
                            };

                            Self::send_proxy_req(&state, req, &uri, &forwarded_by_clone, &forwarded_proto_clone, state.log_headers, state.redacted_hash.clone(), &proxy_domain).await.into_response()
                        }));

                        if let Some(route) = route.clone().strip_suffix("{*path}") {
                            router = router.route(route, any(async move |State(state): State<Arc<OrdinaryAppServerState>>, req: axum::extract::Request| {
                                let uri = req.uri();

                                let query = uri.query();

                                let uri = match query {
                                    Some(q) => if target_base_has_no_path {
                                        format!("{target_base_without_trailing_slash_clone}/{q}")
                                    } else {
                                        format!("{target_base}{q}")
                                    },
                                    None => target_base,
                                };

                                Self::send_proxy_req(&state, req, &uri, &forwarded_by, &forwarded_proto, state.log_headers, state.redacted_hash.clone(), &proxy_domain_clone).await.into_response()
                            }));
                        }
                    } else if let Some(domain) = &proxy.domain {
                        let domain = domain.clone();
                        let domain_clone = domain.clone();
                        let proxy_domain = domain.clone();

                        let server_span = server_span.clone();
                        let request_id_header = HeaderName::from_static(REQUEST_ID_HEADER);

                        let redacted_hash = redacted_hash.clone();
                        let redacted_hash_clone = redacted_hash.clone();

                        let proxy_service = Router::new().fallback(async move |State(state): State<Arc<OrdinaryAppServerState>>, req: axum::extract::Request| {
                            if *state.is_killed.read() {
                                return (
                                    StatusCode::SERVICE_UNAVAILABLE,
                                    [
                                        (CONTENT_TYPE, "text/html")
                                    ],
                                    "<h1>503 Service Unavailable</h1>"
                                ).into_response();
                            }


                            let src_uri = req.uri();

                            let path_and_query = src_uri.path_and_query().map_or(src_uri.path(), |pq| pq.as_str());

                            let target_uri = format!("{target_base_without_trailing_slash}{path_and_query}");

                            Self::send_proxy_req(&state, req, &target_uri, &forwarded_by, &forwarded_proto, state.log_headers, state.redacted_hash.clone(), &proxy_domain).await.into_response()
                        }).with_state(state.clone()).layer(
                            ServiceBuilder::new()
                                .layer(CatchPanicLayer::custom(response_for_panic))
                                .layer(RequestDecompressionLayer::new())
                                .layer(CompressionLayer::new()),
                        ).layer(
                            ServiceBuilder::new()
                                .layer(SetRequestIdLayer::new(
                                    request_id_header.clone(),
                                    MakeRequestUuid,
                                ))
                                .layer(
                                    TraceLayer::new_for_http()
                                        .make_span_with(move |req: &Request<_>| {
                                            let request_id = req.headers().get(REQUEST_ID_HEADER);
                                            let host =
                                                get_host(req.headers(), req.uri()).map(tracing::field::display);

                                            let ip = ordinary_utils::get_display_ip(
                                                log_ips,
                                                req,
                                            );

                                            let query = req.uri().query().map(tracing::field::display);

                                            if let Some(server_span) = &server_span {
                                                server_span.in_scope(|| match request_id {
                                                    Some(rid) => {
                                                        tracing::info_span!(
                                                            "proxy",
                                                            %domain,
                                                            host,
                                                            rid = %rid.to_str().unwrap_or(
                                                                Uuid::new_v4().to_string().as_str()
                                                            ),
                                                            ip,
                                                            path = %req.uri().path(),
                                                            query,
                                                        )
                                                    }
                                                    None => {
                                                        tracing::info_span!(
                                                            "proxy",
                                                            %domain,
                                                            host,
                                                            rid = %Uuid::new_v4(),
                                                            ip,
                                                            path = %req.uri().path(),
                                                            query,
                                                        )
                                                    }
                                                })
                                            } else {
                                                match request_id {
                                                    Some(rid) => {
                                                        tracing::info_span!(
                                                            "proxy",
                                                            %domain,
                                                            host,
                                                            rid = %rid.to_str().unwrap_or(
                                                                Uuid::new_v4().to_string().as_str()
                                                            ),
                                                            ip,
                                                            path = req.uri().path(),
                                                            query,
                                                        )
                                                    }
                                                    None => {
                                                        tracing::info_span!(
                                                            "proxy",
                                                            %domain,
                                                            host,
                                                            rid = %Uuid::new_v4(),
                                                            ip,
                                                            path = %req.uri().path(),
                                                            query,
                                                        )
                                                    }
                                                }
                                            }
                                        })
                                        .on_request(move |req: &Request<_>, _: &Span| {
                                            let hd = log_headers
                                                .then_some(HeadersDebug(req.headers(), redacted_hash.clone()));

                                            #[cfg(tracing_unstable)]
                                            let headers = log_headers.then_some(tracing::field::valuable(&hd));
                                            #[cfg(not(tracing_unstable))]
                                            let headers = log_headers.then_some(tracing::field::debug(&hd));

                                            tracing::info!(
                                                version = ?req.version(),
                                                method = %req.method(),
                                                headers,
                                                "req"
                                            );
                                        })
                                        .on_response(move |res: &Response<_>, latency: Duration, _: &Span| {
                                            let hd = log_headers.then_some(HeadersDebug(
                                                res.headers(),
                                                redacted_hash_clone.clone(),
                                            ));

                                            #[cfg(tracing_unstable)]
                                            let headers = log_headers.then_some(tracing::field::valuable(&hd));

                                            #[cfg(not(tracing_unstable))]
                                            let headers = log_headers.then_some(tracing::field::debug(&hd));

                                            let status = res.status().as_u16();
                                            let latency = LatencyDisplay(latency.as_nanos() as f64);

                                            if status >= 500 {
                                                tracing::error!(status, headers, %latency, "res");
                                            } else if status >= 400 {
                                                tracing::warn!(status, headers, %latency, "res");
                                            } else {
                                                tracing::info!(status, headers, %latency, "res");
                                            }
                                        })
                                        .on_failure(
                                            |error: ServerErrorsFailureClass, _: Duration, _: &Span| {
                                                tracing::error!(
                                                    err = %error,
                                                    "fail"
                                                );
                                            },
                                        ),
                                )
                                .layer(PropagateRequestIdLayer::new(request_id_header))
                                .layer(SetResponseHeaderLayer::if_not_present(
                                    header::SERVER,
                                    HeaderValue::from_static(SERVER),
                                ))
                            ,
                        );

                        proxy_services.insert(domain_clone, (proxy_service, proxy.port));
                    }
                }
            }

            if let Some(action_configs) = &state.config.actions {
                if !action_configs.is_empty() {
                    // todo: handle timeouts
                    router = router.route("/.ordinary/v1/actions/invoke/{idx}", post(ops::actions::invoke));
                }

                for config in action_configs {
                    // todo: default for default should come from Ordinary API
                    let timeout_s = u64::from(
                        config
                            .timeout
                            .unwrap_or(state.config.default_timeout.unwrap_or(10)),
                    );
                    let timeout_layer = TimeoutLayer::with_status_code(
                        StatusCode::REQUEST_TIMEOUT,
                        Duration::from_secs(timeout_s),
                    );

                    for trigger in &config.triggered_by {
                        let (route, mut mr) = match trigger {
                            ActionTrigger::Form {
                                route,
                                method,
                                redirect: _,
                            } => match method {
                                HttpMethod::GET => (route, get(ops::actions::form)),
                                HttpMethod::PUT => (route, put(ops::actions::form)),
                                HttpMethod::POST => (route, post(ops::actions::form)),
                                HttpMethod::DELETE => (route, delete(ops::actions::form)),
                            },
                            ActionTrigger::Json { route, method } => match method {
                                HttpMethod::GET => (route, get(ops::actions::json)),
                                HttpMethod::PUT => (route, put(ops::actions::json)),
                                HttpMethod::POST => (route, post(ops::actions::json)),
                                HttpMethod::DELETE => (route, delete(ops::actions::json)),
                            },
                            _ => {
                                continue;
                            }
                        };

                        mr = mr.route_layer(timeout_layer).route_layer(
                            PropagateHeaderLayer::new(header::VIA)
                        );
                        mr = Self::apply_cors_to_route(&state.config.cors, &config.cors, mr);

                        router = router.route(route, mr);
                    }
                }
            }

            if let Some(template_configs) = &state.config.templates {
                if !template_configs.is_empty() {
                    // todo: handle timeouts
                    router =
                        router.route("/.ordinary/v1/templates/query/{idx}/{*path}", get(ops::templates::query).route_layer(SetResponseHeaderLayer::overriding(
                            ETAG,
                            modify_etag_for_encoding,
                        ))).route_layer(
                            PropagateHeaderLayer::new(header::VIA)
                        );
                }

                for config in template_configs {
                    // todo: default for default should come from Ordinary API
                    let timeout_s = u64::from(
                        config
                            .timeout
                            .unwrap_or(state.config.default_timeout.unwrap_or(10)),
                    );

                    let mut route =
                        get(ops::templates::get).route_layer(ServiceBuilder::new().layer(TimeoutLayer::with_status_code(
                            StatusCode::REQUEST_TIMEOUT,
                            Duration::from_secs(timeout_s),
                        )).layer(SetResponseHeaderLayer::overriding(
                            ETAG,
                            modify_etag_for_encoding,
                        )).layer(
                            PropagateHeaderLayer::new(header::VIA)
                        ));

                    route = Self::apply_cors_to_route(&state.config.cors, &config.cors, route);
                    router = router.route(&config.route, route);
                }
            }

            if let Some(assets) = &config.assets {
                // todo: handle timeouts

                let base_route = if assets.base_route == "/" {
                    ""
                } else {
                    assets.base_route.as_str()
                };

                router = router.route(&format!("{base_route}/{{*path}}"), get(ops::assets::get).route_layer(SetResponseHeaderLayer::overriding(
                    ETAG,
                    modify_etag_for_encoding,
                )).route_layer(
                    PropagateHeaderLayer::new(header::VIA)
                ));

                if assets.append_index_html == Some(true)
                    && assets.skip_base_route_index_html != Some(true)
                {
                    if base_route.is_empty() {
                        router = router.route("/", get(ops::assets::get).route_layer(SetResponseHeaderLayer::overriding(
                            ETAG,
                            modify_etag_for_encoding,
                        )).route_layer(
                            PropagateHeaderLayer::new(header::VIA)
                        ));
                    } else {
                        router = router
                            .route(base_route, get(ops::assets::get))
                            .route(&format!("{base_route}/"), get(ops::assets::get).route_layer(SetResponseHeaderLayer::overriding(
                                ETAG,
                                modify_etag_for_encoding,
                            )).route_layer(
                                PropagateHeaderLayer::new(header::VIA)
                            ));
                    }
                }
            }

            router =
                router.fallback(
                    |State(state): State<Arc<OrdinaryAppServerState>>,
                     uri: Uri,
                     headers: HeaderMap| async move {
                        if let Some(idx) = state.error_template_idx
                            && let Some(err_template) = &state.templates.get(idx as usize)
                        {
                            // todo: base this on accept header

                            let Some(host) = get_host(&headers, &uri) else {
                                tracing::error!("no host");
                                return StatusCode::BAD_REQUEST.into_response();
                            };

                            match err_template.render(
                                host.as_str(),
                                "/404".into(),
                                None,
                                Some(("Not found".into(), 404)),
                                None,
                                &None,
                            ) {
                                Ok(res) => {
                                    if let TemplateResult::Result(bytes) = res {
                                        return (
                                            StatusCode::NOT_FOUND,
                                            [(CONTENT_TYPE, err_template.mime.clone())],
                                            bytes,
                                        )
                                            .into_response();
                                    }
                                }
                                Err(err) => tracing::warn!("{err}"),
                            }
                        } else if let Some(error_config) = &state.config.error
                            && let Some(asset_name) = &error_config.asset
                        {
                            return get_asset_to_res(
                                state.clone(),
                                Some(asset_name.clone()),
                                uri,
                                headers,
                                true,
                            )
                                .into_response();
                        }

                        StatusCode::NOT_FOUND.into_response()
                    },
                );

            let domain = Arc::new(config.domain.clone());
            let domain_clone = config.domain.clone();

            let mut service = router.with_state(state.clone()).layer(
                ServiceBuilder::new()
                    .layer(CatchPanicLayer::custom(response_for_panic))
                    .layer(RequestDecompressionLayer::new())
                    .layer(CompressionLayer::new()),
            );

            if let Some(redirects) = &config.redirects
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
                        move |request: &mut Request<_>| -> Result<(), Response<_>> {
                            let uri = request.uri();

                            if let Some(host) = get_host(request.headers(), uri) {
                                return match redirect_map_clone.get(&host) {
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
                ValidateRequestHeaderLayer::custom(move |_: &mut Request<_>| -> Result<(), Response<_>> {
                    let lock = is_killed_clone.read();

                    if *lock {
                        Err((
                            StatusCode::SERVICE_UNAVAILABLE,
                            [
                                (CONTENT_TYPE, "text/html")
                            ],
                            "<h1>503 Service Unavailable</h1>"
                        ).into_response())
                    } else {
                        Ok(())
                    }
                })
            ));


            service = service.layer(
                ServiceBuilder::new()
                    .layer(SetRequestIdLayer::new(
                        request_id_header.clone(),
                        MakeRequestUuid,
                    ))
                    .layer(
                        TraceLayer::new_for_http()
                            .make_span_with(move |req: &Request<_>| {
                                let request_id = req.headers().get(REQUEST_ID_HEADER);
                                let host =
                                    get_host(req.headers(), req.uri()).map(tracing::field::display);

                                let ip = ordinary_utils::get_display_ip(
                                    log_ips,
                                    req,
                                );

                                let query = req.uri().query().map(tracing::field::display);

                                if let Some(server_span) = &server_span {
                                    server_span.in_scope(|| match request_id {
                                        Some(rid) => {
                                            tracing::info_span!(
                                                "app",
                                                %domain,
                                                host,
                                                rid = %rid.to_str().unwrap_or(
                                                    Uuid::new_v4().to_string().as_str()
                                                ),
                                                ip,
                                                path = %req.uri().path(),
                                                query,
                                            )
                                        }
                                        None => {
                                            tracing::info_span!(
                                                "app",
                                                %domain,
                                                host,
                                                rid = %Uuid::new_v4(),
                                                ip,
                                                path = %req.uri().path(),
                                                query,
                                            )
                                        }
                                    })
                                } else {
                                    match request_id {
                                        Some(rid) => {
                                            tracing::info_span!(
                                                "app",
                                                %domain,
                                                host,
                                                rid = %rid.to_str().unwrap_or(
                                                    Uuid::new_v4().to_string().as_str()
                                                ),
                                                ip,
                                                path = req.uri().path(),
                                                query,
                                            )
                                        }
                                        None => {
                                            tracing::info_span!(
                                                "app",
                                                %domain,
                                                host,
                                                rid = %Uuid::new_v4(),
                                                ip,
                                                path = %req.uri().path(),
                                                query,
                                            )
                                        }
                                    }
                                }
                            })
                            .on_request(move |req: &Request<_>, _: &Span| {
                                let hd = log_headers
                                    .then_some(HeadersDebug(req.headers(), redacted_hash.clone()));

                                #[cfg(tracing_unstable)]
                                let headers = log_headers.then_some(tracing::field::valuable(&hd));

                                #[cfg(not(tracing_unstable))]
                                let headers = log_headers.then_some(tracing::field::debug(&hd));

                                tracing::info!(
                                    version = ?req.version(),
                                    method = %req.method(),
                                    headers,
                                    "req"
                                );
                            })
                            .on_response(move |res: &Response<_>, latency: Duration, _: &Span| {
                                let hd = log_headers.then_some(HeadersDebug(
                                    res.headers(),
                                    redacted_hash_clone.clone(),
                                ));

                                #[cfg(tracing_unstable)]
                                let headers = log_headers.then_some(tracing::field::valuable(&hd));

                                #[cfg(not(tracing_unstable))]
                                let headers = log_headers.then_some(tracing::field::debug(&hd));

                                let status = res.status().as_u16();
                                let latency = LatencyDisplay(latency.as_nanos() as f64);

                                if status >= 500 {
                                    tracing::error!(status, headers, %latency, "res");
                                } else if status >= 400 {
                                    tracing::warn!(status, headers, %latency, "res");
                                } else {
                                    tracing::info!(status, headers, %latency, "res");
                                }
                            })
                            .on_failure(
                                |error: ServerErrorsFailureClass, _: Duration, _: &Span| {
                                    tracing::error!(
                                        err = %error,
                                        "fail"
                                    );
                                },
                            ),
                    )
                    .layer(SetRequestHeaderLayer::overriding(
                        header::VIA,
                        move |req: &Request<_>| {
                            let req_version = match req.version() {
                                Version::HTTP_09 => "0.9",
                                Version::HTTP_10 => "1.0",
                                Version::HTTP_11 => "1.1",
                                Version::HTTP_2 => "2.0",
                                Version::HTTP_3 => "3.0",
                                _ => unreachable!(),
                            };

                            if let Some(api_domain) = &api_domain {
                                HeaderValue::from_str(&format!("{req_version} {api_domain} (ordinaryd)"))
                                    .ok()
                            } else {
                                HeaderValue::from_str(&format!("{req_version} {domain_clone} (ordinaryd)"))
                                    .ok()
                            }
                        },
                    ))
                    .layer(PropagateRequestIdLayer::new(request_id_header))
                    .layer(SetResponseHeaderLayer::if_not_present(
                        header::SERVER,
                        HeaderValue::from_static(SERVER),
                    )),
            );

            if secure {
                service = service.layer(SetResponseHeaderLayer::if_not_present(
                    header::STRICT_TRANSPORT_SECURITY,
                    HeaderValue::from_static("max-age=31536000"),
                ));
            }

            Ok(OrdinaryAppServer {
                config,
                state,
                limits,
                service,
                proxies: Arc::new(proxy_services),
                log_ips,
                log_headers,
            })
        }.instrument(app_span).await
    }

    #[allow(
        clippy::too_many_lines,
        clippy::similar_names,
        clippy::too_many_arguments
    )]
    async fn send_proxy_req(
        state: &Arc<OrdinaryAppServerState>,
        req: axum::extract::Request,
        uri: &str,
        forwarded_by: &str,
        forwarded_proto: &str,
        log_headers: bool,
        redacted_hash: Arc<Option<WrappedRedactedHashingAlg>>,
        proxy_domain: &str,
    ) -> impl IntoResponse {
        let mut headers = req.headers().clone();

        let req_version = match req.version() {
            Version::HTTP_09 => "0.9",
            Version::HTTP_10 => "1.0",
            Version::HTTP_11 => "1.1",
            Version::HTTP_2 => "2.0",
            Version::HTTP_3 => "3.0",
            _ => unreachable!(),
        };

        let via = if let Some(src_via) = headers.get(header::VIA)
            && let Ok(src_via) = src_via.to_str()
        {
            format!("{src_via}, {req_version} {proxy_domain} (ordinaryd)")
        } else {
            format!("{req_version} {proxy_domain} (ordinaryd)")
        };

        if let Ok(via) = HeaderValue::from_str(&via) {
            headers.insert(header::VIA, via);
        }

        let connect_info = req.extensions().get::<ConnectInfo<SocketAddr>>();

        let mut forwarded = if let Some(src_forwarded) = headers.get(header::FORWARDED)
            && let Ok(src_forwarded) = src_forwarded.to_str()
        {
            format!("{src_forwarded}, by={forwarded_by}")
        } else {
            format!("by={forwarded_by}")
        };

        if let Some(addr) = connect_info {
            let ip = get_mapped_ip_for_addr(&addr.0);
            let ip_str = ip.to_string();

            if ip.is_ipv6() {
                forwarded = format!("{forwarded};for=\"[{ip_str}]\"");
            } else {
                forwarded = format!("{forwarded};for={ip_str}");
            }

            let forwarded_for = if let Some(src_forwarded_for) = headers.get("x-forwarded-for")
                && let Ok(src_forwarded_for) = src_forwarded_for.to_str()
            {
                format!("{src_forwarded_for}, {ip_str}")
            } else {
                ip_str
            };

            if let Ok(forwarded_for) = HeaderValue::from_str(&forwarded_for) {
                headers.insert(HeaderName::from_static("x-forwarded-for"), forwarded_for);
            }
        }

        if let Some(host) = get_host(req.headers(), req.uri()) {
            forwarded = format!("{forwarded};host={host}");

            if let Ok(forwarded_host) = HeaderValue::from_str(host.as_str()) {
                headers.insert(HeaderName::from_static("x-forwarded-host"), forwarded_host);
            }
        }

        forwarded = format!("{forwarded};proto={forwarded_proto}");

        if let Ok(forwarded_proto) = HeaderValue::from_str(forwarded_proto) {
            headers.insert(
                HeaderName::from_static("x-forwarded-proto"),
                forwarded_proto,
            );
        }

        if let Ok(forwarded) = HeaderValue::from_str(&forwarded) {
            headers.insert(header::FORWARDED, forwarded);
        }

        let method = req.method().clone();

        let req = if matches!(method, Method::POST | Method::PUT | Method::PATCH) {
            let mut req = req.map(|body| reqwest::Body::wrap_stream(body.into_data_stream()));
            match uri.parse::<Uri>() {
                Ok(uri) => {
                    *req.uri_mut() = uri;
                }
                Err(err) => {
                    tracing::error!(%err);
                    return StatusCode::BAD_REQUEST.into_response();
                }
            }

            *req.method_mut() = method;
            *req.headers_mut() = headers;

            reqwest::Request::try_from(req)
        } else {
            match uri.parse() {
                Ok(uri) => {
                    let mut req = reqwest::Request::new(method, uri);
                    *req.headers_mut() = headers;

                    Ok(req)
                }
                Err(err) => {
                    tracing::error!(%err);
                    return StatusCode::BAD_REQUEST.into_response();
                }
            }
        };

        let start = Instant::now();

        let res = match req {
            Ok(req) => {
                {
                    let hd =
                        log_headers.then_some(HeadersDebug(req.headers(), redacted_hash.clone()));

                    #[cfg(tracing_unstable)]
                    let headers = log_headers.then_some(tracing::field::valuable(&hd));
                    #[cfg(not(tracing_unstable))]
                    let headers = log_headers.then_some(tracing::field::debug(&hd));

                    tracing::info!(
                        version = ?req.version(),
                        method = %req.method(),
                        headers,
                        "fwd:req"
                    );
                }

                state.reqwest_client.execute(req).await
            }
            Err(err) => {
                tracing::error!(%err);
                return StatusCode::BAD_REQUEST.into_response();
            }
        };

        match res {
            Ok(res) => {
                {
                    let hd = log_headers.then_some(HeadersDebug(res.headers(), redacted_hash));

                    #[cfg(tracing_unstable)]
                    let headers = log_headers.then_some(tracing::field::valuable(&hd));
                    #[cfg(not(tracing_unstable))]
                    let headers = log_headers.then_some(tracing::field::debug(&hd));

                    let status = res.status().as_u16();
                    let latency = LatencyDisplay(start.elapsed().as_nanos() as f64);

                    if status >= 500 {
                        tracing::error!(status, headers, %latency, "fwd:res");
                    } else if status >= 400 {
                        tracing::warn!(status, headers, %latency, "fwd:res");
                    } else {
                        tracing::info!(status, headers, %latency, "fwd:res");
                    }
                }

                let mut response_builder = Response::builder().status(res.status());

                if let Some(headers) = response_builder.headers_mut() {
                    *headers = res.headers().clone();

                    let res_version = match res.version() {
                        Version::HTTP_09 => "0.9",
                        Version::HTTP_10 => "1.0",
                        Version::HTTP_11 => "1.1",
                        Version::HTTP_2 => "2.0",
                        Version::HTTP_3 => "3.0",
                        _ => unreachable!(),
                    };

                    let via = if let Some(src_via) = headers.get(header::VIA)
                        && let Ok(src_via) = src_via.to_str()
                    {
                        format!("{src_via}, {res_version} {proxy_domain} (ordinaryd)")
                    } else {
                        format!("{res_version} {proxy_domain} (ordinaryd)")
                    };

                    if let Ok(via) = HeaderValue::from_str(&via) {
                        headers.insert(header::VIA, via);
                    }
                }

                match response_builder.body(Body::from_stream(res.bytes_stream())) {
                    Ok(res) => res.into_response(),
                    Err(err) => {
                        tracing::error!(%err);
                        StatusCode::BAD_REQUEST.into_response()
                    }
                }
            }
            Err(err) => {
                tracing::error!(%err);
                StatusCode::BAD_REQUEST.into_response()
            }
        }
    }

    #[allow(clippy::ref_option)]
    fn apply_cors_to_route(
        base_cors: &Option<HttpCors>,
        route_cors: &Option<HttpCors>,
        route: MethodRouter<Arc<OrdinaryAppServerState>>,
    ) -> MethodRouter<Arc<OrdinaryAppServerState>> {
        if let Some(cors_config) = &route_cors {
            let cors_config = if let Some(base_cors) = &base_cors {
                cors_config.overwrite(base_cors)
            } else {
                cors_config.clone()
            };

            let mut cors_layer = CorsLayer::new();

            if let Some(allow_credentials) = cors_config.allow_credentials {
                cors_layer = cors_layer.allow_credentials(allow_credentials);
            }

            if let Some(allow_headers) = cors_config.allow_headers {
                match allow_headers {
                    HttpCorsAllowHeaders::Any => {
                        cors_layer = cors_layer.allow_headers(Any);
                    }
                    HttpCorsAllowHeaders::Headers(headers) => {
                        cors_layer = cors_layer.allow_headers(
                            headers
                                .iter()
                                .filter_map(|v| HeaderName::from_str(v.as_str()).ok())
                                .collect::<Vec<_>>(),
                        );
                    }
                }
            }

            if let Some(max_age) = cors_config.max_age {
                cors_layer = cors_layer.max_age(Duration::from_secs(u64::from(max_age)));
            }

            if let Some(allow_methods) = cors_config.allow_methods {
                match allow_methods {
                    HttpCorsAllowMethods::Any => {
                        cors_layer = cors_layer.allow_methods(Any);
                    }
                    HttpCorsAllowMethods::Methods(methods) => {
                        cors_layer = cors_layer.allow_methods(
                            methods
                                .iter()
                                .filter_map(|v| Method::from_str(v.as_str()).ok())
                                .collect::<Vec<_>>(),
                        );
                    }
                }
            }

            if let Some(allow_origin) = cors_config.allow_origin {
                match allow_origin {
                    HttpCorsAllowOrigin::Any => {
                        cors_layer = cors_layer.allow_origin(Any);
                    }
                    HttpCorsAllowOrigin::Origins(origins) => {
                        cors_layer = cors_layer.allow_origin(
                            origins
                                .iter()
                                .filter_map(|v| HeaderValue::from_str(v.as_str()).ok())
                                .collect::<Vec<_>>(),
                        );
                    }
                }
            }

            if let Some(expose_headers) = cors_config.expose_headers {
                match expose_headers {
                    HttpCorsExposeHeaders::Any => {
                        cors_layer = cors_layer.expose_headers(Any);
                    }
                    HttpCorsExposeHeaders::Headers(headers) => {
                        cors_layer = cors_layer.expose_headers(
                            headers
                                .iter()
                                .filter_map(|v| HeaderName::from_str(v.as_str()).ok())
                                .collect::<Vec<_>>(),
                        );
                    }
                }
            }

            if let Some(allow_private_network) = cors_config.allow_private_network {
                cors_layer = cors_layer.allow_private_network(allow_private_network);
            }

            return route.route_layer(cors_layer);
        }

        route
    }

    pub fn get_invite(
        &self,
        api_domain: &str,
        api_account: &str,
        custom_claims: Option<Bytes>,
    ) -> anyhow::Result<Bytes> {
        self.state
            .auth
            .api_invite_get(api_domain, api_account, custom_claims)
    }

    pub fn list_accounts(&self) -> anyhow::Result<Bytes> {
        self.state.auth.list_accounts()
    }

    pub fn list_items(&self, model_idx: u8, cursor: Option<&[u8]>) -> anyhow::Result<Bytes> {
        self.state.storage.model.list_model(model_idx, cursor)
    }

    pub async fn update_content(&self, objects: &Vec<ContentObject>) -> anyhow::Result<()> {
        let storage_span = tracing::info_span!("storage");
        let span = storage_span.in_scope(|| tracing::info_span!("content"));

        span.in_scope(|| self.state.storage.content.update(objects))?;

        let span = storage_span.in_scope(|| tracing::info_span!("cache"));
        async {
            self.state
                .storage
                .cache
                .dependency_evict(vec![CacheDependency::Content])
                .await
        }
        .instrument(span)
        .await?;

        Ok(())
    }

    pub fn put_secret(&self, name: &str, secret: &[u8]) -> anyhow::Result<()> {
        let storage_span = tracing::info_span!("storage");
        let span = storage_span.in_scope(|| tracing::info_span!("secrets"));

        span.in_scope(|| self.state.storage.secrets.put(name, secret))?;

        Ok(())
    }

    #[allow(clippy::too_many_lines)]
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

                let mime = if let Some(ext_str) = path.rsplit_once('.').map(|(_, ext)| ext) {
                    if ext_str == "map" {
                        if let Some(path_without_map) = path.strip_suffix(".map")
                            && let Some(ext) = path_without_map.rsplit_once('.').map(|(_, ext)| ext)
                        {
                            if ext == "css" {
                                if !self
                                    .limits
                                    .storage
                                    .assets
                                    .allowed_extensions
                                    .contains(&"css.map".to_owned())
                                {
                                    bail!("extension '.css.map' is not allowed");
                                }

                                mime::APPLICATION_JSON
                            } else {
                                bail!("extension '.{ext}.map' is not allowed");
                            }
                        } else {
                            bail!("extension '.map' is not allowed");
                        }
                    } else {
                        if !self
                            .limits
                            .storage
                            .assets
                            .allowed_extensions
                            .contains(&ext_str.to_string())
                        {
                            bail!("extension '.{ext_str}' is not allowed");
                        }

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
                    }
                } else {
                    mime::APPLICATION_OCTET_STREAM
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

                Ok(())
            } else {
                bail!("no assets configured for this project")
            }
        }
        .instrument(span)
        .await
    }

    // todo: compress on client
    #[allow(clippy::too_many_lines)]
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
            etag.push(compression.as_char());

            match compression {
                CompressionAlgorithm::Gzip => {
                    let mut encoder = GzipEncoder::new(Vec::new());
                    encoder.write_all(content).await?;
                    encoder.shutdown().await?;
                    asset_builder_vec.push(flexbuffers::Blob(encoder.into_inner().as_slice()));
                }
                CompressionAlgorithm::Zstd { level } => {
                    let mut encoder =
                        ZstdEncoder::with_quality(Vec::new(), Level::Precise(i32::from(*level)));
                    encoder.write_all(content).await?;
                    encoder.shutdown().await?;
                    asset_builder_vec.push(flexbuffers::Blob(encoder.into_inner().as_slice()));
                }
                CompressionAlgorithm::Brotli => {
                    let mut encoder = BrotliEncoder::new(Vec::new());
                    encoder.write_all(content).await?;
                    encoder.shutdown().await?;
                    asset_builder_vec.push(flexbuffers::Blob(encoder.into_inner().as_slice()));
                }
                CompressionAlgorithm::Deflate => {
                    let mut encoder = ZlibEncoder::new(Vec::new());
                    encoder.write_all(content).await?;
                    encoder.shutdown().await?;
                    asset_builder_vec.push(flexbuffers::Blob(encoder.into_inner().as_slice()));
                }
                CompressionAlgorithm::All => {
                    tracing::error!("should not be able to hit 'CompressionAlgorithm::All'");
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

    pub async fn set_template(
        &self,
        pos: u8,
        bin: &[u8],
        csp_style: Option<Vec<String>>,
        csp_script: Option<Vec<String>>,
        secure: bool,
    ) -> anyhow::Result<String> {
        let span = tracing::info_span!(
            "template",
            nm = tracing::field::Empty,
            i = tracing::field::Empty
        );

        async {
            if let Some(template) = self.state.templates.get(pos as usize) {
                span.record("nm", tracing::field::display(&template.config.name));
                span.record("i", template.config.idx);

                template
                    .set_wasm(bin, &self.config, csp_style, csp_script, secure)
                    .await?;

                Ok(template.config.name.clone())
            } else {
                bail!("no template with idx: {pos}")
            }
        }
        .instrument(span.clone())
        .await
    }

    pub async fn set_action(&self, pos: u8, bin: &[u8]) -> anyhow::Result<String> {
        let span = tracing::info_span!(
            "action",
            nm = tracing::field::Empty,
            i = tracing::field::Empty
        );

        if let Some(action) = self.state.actions.get(pos as usize) {
            span.record("nm", tracing::field::display(&action.config.name));
            span.record("i", action.config.idx);

            async { action.set_wasm(bin).await }
                .instrument(span)
                .await?;

            Ok(action.config.name.clone())
        } else {
            span.in_scope(|| bail!("no action with idx: {pos}"))
        }
    }

    pub async fn handle_stream(
        span: &Span,
        tower_service: Router,
        addr: SocketAddr,
        stream: TokioIo<TlsStream<TcpStream>>,
        signal_tx: &Sender<()>,
        close_rx: &Receiver<()>,
        terminate_rx: Option<&mut Receiver<bool>>,
    ) {
        let hyper_service = hyper::service::service_fn(move |request: Request<Incoming>| {
            let mut tower_service = Extension(ConnectInfo(addr)).layer(tower_service.clone());
            tower_service.call(request)
        });

        let mut builder = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new());
        builder.http2().enable_connect_protocol();

        let signal_tx = signal_tx.clone();
        let close_rx = close_rx.clone();
        let span = span.clone();

        let mut conn = pin!(builder.serve_connection_with_upgrades(stream, hyper_service));
        let mut signal_closed = pin!(signal_tx.closed().fuse());

        if let Some(terminate_rx) = terminate_rx {
            loop {
                tokio::select! {
                    result = conn.as_mut() => {
                        match result {
                            Ok(()) => span.in_scope(|| tracing::info!("closed")),
                            Err(err) => span.in_scope(|| tracing::warn!(%err, "connection")),
                        }

                        break;
                    }
                    () = &mut signal_closed => {
                        span.in_scope(|| tracing::warn!("shutdown"));
                        conn.as_mut().graceful_shutdown();
                    }
                    _ = terminate_rx.changed() => {
                        span.in_scope(|| tracing::warn!("shutdown"));
                        conn.as_mut().graceful_shutdown();
                    }
                }
            }
        } else {
            loop {
                tokio::select! {
                    result = conn.as_mut() => {
                        match result {
                            Ok(()) => span.in_scope(|| tracing::info!("closed")),
                            Err(err) => span.in_scope(|| tracing::warn!(%err, "connection")),
                        }

                        break;
                    }
                    () = &mut signal_closed => {
                        span.in_scope(|| tracing::warn!("shutdown"));
                        conn.as_mut().graceful_shutdown();
                    }
                }
            }
        }
        drop(close_rx);
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn handle_handshake(
        tls_span: &Span,
        acme_span: &Span,
        start_handshake: StartHandshake<TcpStream>,
        tower_service: Router,
        addr: SocketAddr,
        challenge_rustls_config: Arc<ServerConfig>,
        default_rustls_config: Arc<ServerConfig>,
        signal_tx: &Sender<()>,
        close_rx: &Receiver<()>,
        terminate_rx: Option<&mut Receiver<bool>>,
    ) -> anyhow::Result<()> {
        if is_tls_alpn_challenge(&start_handshake.client_hello()) {
            async {
                tracing::info!(evt = %"validation", "TLS-ALPN-01");

                let mut tls = start_handshake.into_stream(challenge_rustls_config).await?;
                tls.shutdown().await?;

                anyhow::Ok(())
            }
            .instrument(acme_span.clone())
            .await?;
        } else {
            tls_span.in_scope(|| tracing::info!("connecting"));
            let as_stream = start_handshake.into_stream(default_rustls_config).await?;

            let stream = TokioIo::new(as_stream);

            Self::handle_stream(
                tls_span,
                tower_service,
                addr,
                stream,
                signal_tx,
                close_rx,
                terminate_rx,
            )
            .await;
        }

        Ok(())
    }

    #[allow(clippy::too_many_lines)]
    pub async fn start<P, F>(
        &self,
        listener: TcpListener,
        redirect_listener: Option<TcpListener>,
        proxy_listeners: Option<HashMap<String, TcpListener>>,
        mode: SecurityMode<P>,
        configs: Option<(Arc<ServerConfig>, Arc<ServerConfig>)>,
        signal: fn() -> F,
    ) -> anyhow::Result<()>
    where
        P: AsRef<Path>,
        F: Future<Output = ()> + Send + 'static,
    {
        let span = tracing::info_span!("server", pid = process::id(), domain = &self.config.domain);
        let span_clone = span.clone();

        let redacted_hash = if let Some(logging) = &self.config.logging
            && let Some(server) = &logging.server
            && let Some(credentials) = &server.credentials
        {
            Arc::new(Some(WrappedRedactedHashingAlg(credentials.clone())))
        } else {
            Arc::new(None)
        };

        let mut cnames = HashSet::new();

        if let Some(c) = &self.config.cnames {
            for cname in c {
                cnames.insert(cname.clone());
            }
        }

        let cnames = Arc::new(cnames);
        let cnames_clone = cnames.clone();

        if let Some(listener) = redirect_listener {
            let domain = self.config.domain.clone();

            let log_ips = self.log_ips;
            let log_headers = self.log_headers;

            let request_id_header = HeaderName::from_static(REQUEST_ID_HEADER);

            let local_addr = listener.local_addr()?;

            tokio::spawn(async move {
                span_clone.in_scope(|| tracing::info!("listening on {}", local_addr));

                let handler = async move |uri: Uri,
                                          headers: HeaderMap|
                            -> anyhow::Result<Redirect, StatusCode> {
                    // todo: handle localhost redirecting
                    if let Some(host) = get_host(&headers, &uri)
                        && (host == domain || cnames_clone.contains(&host))
                        && let Some(path_and_query) = uri.path_and_query()
                    {
                        return Ok(Redirect::permanent(&format!(
                            "https://{host}{}",
                            path_and_query.as_str()
                        )));
                    }

                    Err(StatusCode::NOT_FOUND)
                };

                let service = redirect_service(
                    span_clone,
                    redacted_hash,
                    log_ips,
                    log_headers,
                    request_id_header,
                    handler,
                    (),
                    None,
                );

                if let Err(err) = axum::serve(
                    listener,
                    service.into_make_service_with_connect_info::<SocketAddr>(),
                )
                .with_graceful_shutdown(signal())
                .await
                {
                    tracing::error!(%err, "server closed");
                }
            });
        }

        let local_addr = listener.local_addr()?;
        let log_ips = self.log_ips;

        match mode {
            SecurityMode::Insecure => {
                if let Some(proxy_listeners) = proxy_listeners {
                    for (domain, listener) in proxy_listeners {
                        let local_addr = listener.local_addr()?;

                        if let Some((router, _)) = self.proxies.get(&domain) {
                            span.in_scope(|| {
                                tracing::info!(server = %"proxy", addr = %local_addr, provision = %"none", "listening");
                            });

                            let service = router.clone();

                            tokio::spawn(async move {
                                if let Err(err) = axum::serve(
                                    listener,
                                    service.into_make_service_with_connect_info::<SocketAddr>(),
                                )
                                .with_graceful_shutdown(signal())
                                .await
                                {
                                    tracing::error!(%err, "server closed");
                                }
                            });
                        }
                    }
                }

                span.in_scope(|| {
                    tracing::info!(server = %"primary", addr = %local_addr, provision = %"none", "listening");
                });

                let service = self.service.clone();

                axum::serve(
                    listener,
                    service.into_make_service_with_connect_info::<SocketAddr>(),
                )
                .with_graceful_shutdown(signal())
                .await?;

                Ok(())
            }
            SecurityMode::Secure(cert_dir_path, provision) => {
                let span_clone = span.clone();

                let (signal_tx, signal_rx) = watch::channel(());
                let (close_tx, close_rx) = watch::channel(());

                tokio::spawn(async move {
                    signal().await;

                    span_clone.in_scope(|| {
                        tracing::warn!("graceful shutdown");
                    });

                    drop(signal_rx);
                });

                match provision {
                    ProvisionMode::Localhost => {
                        let cert_dir_path = cert_dir_path.as_ref();

                        ordinary_utils::generate_self_signed_localhost_certs(cert_dir_path)?;

                        let rustls_config = rustls_server_config(
                            cert_dir_path.join("key.pem"),
                            cert_dir_path.join("crt.pem"),
                        )?;

                        if let Some(proxy_listeners) = proxy_listeners {
                            let rustls_config = rustls_config.clone();

                            let signal_tx = signal_tx.clone();
                            let close_rx = close_rx.clone();
                            let span_clone = span.clone();

                            for (domain, listener) in proxy_listeners {
                                let local_addr = listener.local_addr()?;
                                let span_clone = span_clone.clone();

                                if let Some((router, _)) = self.proxies.get(&domain) {
                                    let tls_acceptor = TlsAcceptor::from(rustls_config.clone());
                                    span_clone.in_scope(|| {
                                        tracing::info!(server = %"proxy", addr = %local_addr, provision = %"localhost", "listening");
                                    });

                                    let service = router.clone();

                                    let signal_tx = signal_tx.clone();
                                    let close_rx = close_rx.clone();

                                    tokio::spawn(async move {
                                        loop {
                                            let span = span_clone.clone();
                                            if let Ok((cnx, addr)) = tokio::select! {
                                                conn = listener.accept() => conn,
                                                () = signal_tx.closed() => {
                                                    span.in_scope(|| {
                                                        tracing::warn!("not accepting new connections");
                                                    });
                                                    break;
                                                }
                                            } {
                                                let tower_service = service.clone();
                                                let tls_acceptor = tls_acceptor.clone();

                                                let signal_tx = signal_tx.clone();
                                                let close_rx = close_rx.clone();

                                                tokio::spawn(async move {
                                                    // todo: determine a better timeout
                                                    match timeout(
                                                        Duration::from_secs(3),
                                                        tls_acceptor.accept(cnx),
                                                    )
                                                    .await
                                                    {
                                                        Ok(stream) => {
                                                            let stream = match stream {
                                                                Ok(stream) => TokioIo::new(stream),
                                                                Err(err) => {
                                                                    span.in_scope(|| {
                                                                        if log_ips {
                                                                            let ip = get_mapped_ip_for_addr(
                                                                                &addr
                                                                            );

                                                                            tracing::warn!(%ip, port = addr.port(), %err, "accept");
                                                                        } else {
                                                                            tracing::warn!(%err, "accept");
                                                                        }
                                                                    });

                                                                    return;
                                                                }
                                                            };

                                                            Self::handle_stream(
                                                                &span,
                                                                tower_service,
                                                                addr,
                                                                stream,
                                                                &signal_tx,
                                                                &close_rx,
                                                                None,
                                                            )
                                                            .await;
                                                        }
                                                        Err(_) => {
                                                            span.in_scope(|| {
                                                                if log_ips {
                                                                    let ip = get_mapped_ip_for_addr(
                                                                        &addr
                                                                    );

                                                                    tracing::warn!(%ip, port = addr.port(), "timeout");
                                                                } else {
                                                                    tracing::warn!("timeout");
                                                                }
                                                            });
                                                        }
                                                    }
                                                });
                                            }
                                        }
                                    });
                                }
                            }
                        }

                        let tls_acceptor = TlsAcceptor::from(rustls_config);
                        span.in_scope(|| {
                            tracing::info!(server = %"primary", addr = %local_addr, provision = %"localhost", "listening");
                        });

                        loop {
                            let span = span.clone();
                            let (cnx, addr) = tokio::select! {
                                conn = listener.accept() => conn?,
                                () = signal_tx.closed() => {
                                    span.in_scope(|| {
                                       tracing::warn!("not accepting new connections");
                                    });
                                    break;
                                }
                            };

                            let tower_service = self.service.clone();
                            let tls_acceptor = tls_acceptor.clone();

                            let signal_tx = signal_tx.clone();
                            let close_rx = close_rx.clone();

                            tokio::spawn(async move {
                                // todo: determine a better timeout
                                match timeout(Duration::from_secs(3), tls_acceptor.accept(cnx))
                                    .await
                                {
                                    Ok(stream) => {
                                        let stream = match stream {
                                            Ok(stream) => TokioIo::new(stream),
                                            Err(err) => {
                                                span.in_scope(|| {
                                                    if log_ips {
                                                        let ip = get_mapped_ip_for_addr(
                                                            &addr
                                                        );

                                                        tracing::warn!(%ip, port = addr.port(), %err, "accept");
                                                    } else {
                                                        tracing::warn!(%err, "accept");
                                                    }
                                                });

                                                return;
                                            }
                                        };

                                        Self::handle_stream(
                                            &span,
                                            tower_service,
                                            addr,
                                            stream,
                                            &signal_tx,
                                            &close_rx,
                                            None,
                                        )
                                        .await;
                                    }
                                    Err(_) => {
                                        span.in_scope(|| {
                                            if log_ips {
                                                let ip = get_mapped_ip_for_addr(&addr);

                                                tracing::warn!(%ip, port = addr.port(), "timeout");
                                            } else {
                                                tracing::warn!("timeout");
                                            }
                                        });
                                    }
                                }
                            });
                        }
                    }
                    ProvisionMode::Staging | ProvisionMode::Production => {
                        let (state, (challenge_rustls_config, default_rustls_config)) =
                            if let Some(configs) = configs {
                                (None, configs)
                            } else {
                                let contacts = self
                                    .config
                                    .contacts
                                    .as_ref()
                                    .unwrap_or(&vec![])
                                    .iter()
                                    .map(|c| format!("mailto:{c}"))
                                    .collect::<Vec<String>>();

                                let cache_path = Path::new(cert_dir_path.as_ref()).join("cache");

                                let mut domains = vec![&self.config.domain];

                                if let Some(cnames) = &self.config.cnames {
                                    for cname in cnames {
                                        domains.push(cname);
                                    }

                                    if let Some(proxies) = &self.config.proxies {
                                        for proxy in proxies {
                                            if let Some(custom_domain) = &proxy.domain {
                                                domains.push(custom_domain);
                                            }
                                        }
                                    }
                                }

                                let state = AcmeConfig::new(domains)
                                    .contact(contacts)
                                    .cache_option(Some(DirCache::new(cache_path)))
                                    .directory_lets_encrypt(provision == ProvisionMode::Production)
                                    .state();

                                let challenge_rustls_config = state.challenge_rustls_config();
                                let mut default_rustls_config =
                                    ServerConfig::builder_with_provider(Arc::new(
                                        ring::default_provider(),
                                    ))
                                    .with_safe_default_protocol_versions()?
                                    .with_no_client_auth()
                                    .with_cert_resolver(state.resolver());

                                default_rustls_config.alpn_protocols =
                                    vec![b"h2".to_vec(), b"http/1.1".to_vec()];

                                let default_rustls_config = Arc::new(default_rustls_config);

                                (
                                    Some(state),
                                    (challenge_rustls_config, default_rustls_config),
                                )
                            };

                        let provision_str = match provision {
                            ProvisionMode::Production => "production",
                            ProvisionMode::Staging => "staging",
                            _ => unreachable!(),
                        };

                        let acme_span = span.in_scope(|| {
                            tracing::info_span!(
                                "acme",
                                domain = %self.config.domain,
                                cnames = ?self.config.cnames.clone().unwrap_or_default(),
                                provision = %provision_str
                            )
                        });

                        if let Some(state) = state {
                            ordinary_utils::acme_task(
                                acme_span.clone(),
                                state,
                                signal_tx.clone(),
                                None,
                            );
                        }

                        span.in_scope(|| {
                            tracing::info!(
                                provision = %provision_str,
                                "listening on {}",
                                local_addr
                            );
                        });

                        let domain = Arc::new(self.config.domain.clone());

                        loop {
                            let span = span.clone();

                            let (cnx, addr) = tokio::select! {
                                conn = listener.accept() => conn?,
                                () = signal_tx.closed() => {
                                    span.in_scope(|| {
                                       tracing::warn!("not accepting new connections");
                                    });
                                    break;
                                }
                            };

                            let tower_service = self.service.clone();
                            let proxies = self.proxies.clone();

                            let challenge_rustls_config = challenge_rustls_config.clone();
                            let default_rustls_config = default_rustls_config.clone();
                            let acme_span = acme_span.clone();
                            let cnames = cnames.clone();
                            let signal_tx = signal_tx.clone();
                            let close_rx = close_rx.clone();
                            let domain = domain.clone();

                            tokio::spawn(async move {
                                // todo: determine a better timeout
                                match timeout(
                                    Duration::from_secs(3),
                                    LazyConfigAcceptor::new(Acceptor::default(), cnx),
                                )
                                .await
                                {
                                    Ok(start_handshake) => {
                                        let start_handshake = match start_handshake {
                                            Ok(start_handshake) => start_handshake,
                                            Err(err) => {
                                                if log_ips {
                                                    let ip = get_mapped_ip_for_addr(&addr);

                                                    let tls_span = span.in_scope(|| {
                                                        tracing::error_span!(
                                                            "tls",
                                                            %ip,
                                                            port = addr.port()
                                                        )
                                                    });

                                                    tls_span.in_scope(
                                                        || tracing::error!(%err, "accept"),
                                                    );
                                                } else {
                                                    let tls_span = span
                                                        .in_scope(|| tracing::error_span!("tls"));

                                                    tls_span.in_scope(
                                                        || tracing::error!(%err, "accept"),
                                                    );
                                                }

                                                return;
                                            }
                                        };

                                        if let Some(sni) =
                                            start_handshake.client_hello().server_name()
                                        {
                                            let tls_span = span.in_scope(|| {
                                                if log_ips {
                                                    let ip = get_mapped_ip_for_addr(
                                                        &addr
                                                    );

                                                    tracing::info_span!("tls", %sni, %ip, port = addr.port())
                                                } else {
                                                    tracing::info_span!("tls", %sni)
                                                }
                                            });

                                            if sni == *domain || cnames.contains(sni) {
                                                if let Err(err) = Self::handle_handshake(
                                                    &tls_span,
                                                    &acme_span,
                                                    start_handshake,
                                                    tower_service,
                                                    addr,
                                                    challenge_rustls_config,
                                                    default_rustls_config,
                                                    &signal_tx,
                                                    &close_rx,
                                                    None,
                                                )
                                                .await
                                                {
                                                    tls_span.in_scope(|| {
                                                        tracing::error!(%err, "handshake");
                                                    });
                                                }
                                            } else if let Some(proxy_service) = proxies.get(sni) {
                                                let proxy_service = proxy_service.0.clone();

                                                if let Err(err) = Self::handle_handshake(
                                                    &tls_span,
                                                    &acme_span,
                                                    start_handshake,
                                                    proxy_service,
                                                    addr,
                                                    challenge_rustls_config,
                                                    default_rustls_config,
                                                    &signal_tx,
                                                    &close_rx,
                                                    None,
                                                )
                                                .await
                                                {
                                                    tls_span.in_scope(|| {
                                                        tracing::error!(%err, "handshake");
                                                    });
                                                }
                                            } else {
                                                tls_span.in_scope(|| tracing::warn!("no match"));
                                            }
                                        } else {
                                            let tls_span = span.in_scope(|| {
                                                if log_ips {
                                                    let ip = get_mapped_ip_for_addr(&addr);

                                                    tracing::info_span!(
                                                        "tls",
                                                        %ip,
                                                        port = addr.port()
                                                    )
                                                } else {
                                                    tracing::info_span!("tls")
                                                }
                                            });

                                            tls_span.in_scope(|| tracing::warn!("no sni"));
                                        }
                                    }
                                    Err(_) => {
                                        if log_ips {
                                            let ip = get_mapped_ip_for_addr(&addr);

                                            let tls_span = span.in_scope(|| {
                                                tracing::error_span!("tls", %ip, port = addr.port())
                                            });

                                            tls_span.in_scope(|| tracing::error!("timeout"));
                                        } else {
                                            let tls_span =
                                                span.in_scope(|| tracing::error_span!("tls"));

                                            tls_span.in_scope(|| tracing::error!("timeout"));
                                        }
                                    }
                                }
                            });
                        }
                    }
                }

                drop(close_rx);
                drop(listener);

                span.in_scope(|| {
                    tracing::warn!(
                        "waiting for {} task(s) to finish",
                        close_tx.receiver_count()
                    );
                });
                close_tx.closed().await;

                Ok(())
            }
        }
    }
}
