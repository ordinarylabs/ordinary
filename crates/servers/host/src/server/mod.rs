// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

pub(crate) mod apps;
pub(crate) mod auth;
pub(crate) mod openapi;
pub(crate) mod ops;
pub mod router;
mod start;
pub mod web;

use axum::Router;
use hashbrown::{HashMap, HashSet};
use ordinary_app::server::OrdinaryAppServer;
#[cfg(feature = "server")]
use ordinary_config::OrdinaryHostLimits;
use ordinary_monitor::service::OrdinaryMonitorService;
use ordinary_server_utils::{NODE_ID, ORDINARYD_SEMVER, Servers as UtilsServers};
use ordinary_storage::OrdinaryStorage;
use parking_lot::RwLock;
use rand_chacha::rand_core::Rng;
use rand_chacha::rand_core::SeedableRng;
use saferlmdb::{EnvBuilder, Environment};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::net::SocketAddr;

use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

use tokio_rustls::rustls::ServerConfig;
use tracing::{Instrument, Span};

use ordinary_auth::{AuthClient, OrdinaryAccount, OrdinaryAuth};

use crate::server::auth::AccountLockManager;
use crate::{host_account_claims, host_invite_claims};
use anyhow::bail;
use getrandom::SysRng;
use metrics_exporter_prometheus::PrometheusHandle;
use ordinary_config::{
    AccessTokenConfig, AuthConfig, HOST_CONFIG_FILENAME, InviteConfig, InviteMode, MfaConfig,
    OrdinaryHostConfig, PasswordConfig, TotpConfig,
};
use ordinary_monitor::tracing::logger::OrdinaryLogger;
use rustc_hash::FxHashMap;
use tokio::sync::watch::{Receiver, Sender};
use x25519_dalek::{PublicKey, StaticSecret};

pub struct WrappedOrdinaryAppServer {
    app: Arc<OrdinaryAppServer>,
    terminate_tx: Sender<bool>,
    terminate_rx: Receiver<bool>,
    dh_keypair: (StaticSecret, PublicKey),
    acme_tls: Option<Arc<ServerConfig>>,
    server_tls: Option<Arc<ServerConfig>>,
}

pub struct WrappedOrdinaryProxyServer {
    service: Router,
    acme_tls: Option<Arc<ServerConfig>>,
    server_tls: Option<Arc<ServerConfig>>,
    terminate_rx: Receiver<bool>,
}

type Dbs = Arc<
    tokio::sync::Mutex<
        HashMap<String, (Arc<Environment>, Arc<OrdinaryAuth>, Arc<OrdinaryStorage>)>,
    >,
>;

#[derive(Clone)]
pub enum Server {
    Host {
        service: Arc<Router>,
        acme_tls: Option<Arc<ServerConfig>>,
        server_tls: Option<Arc<ServerConfig>>,
    },
    App(Arc<WrappedOrdinaryAppServer>),
    HttpProxy(Arc<WrappedOrdinaryProxyServer>),
    TcpProxy {
        addr: SocketAddr,
        acme_tls: Option<Arc<ServerConfig>>,
        server_tls: Option<Arc<ServerConfig>>,
        terminate_rx: Receiver<bool>,
    },
}

impl Server {
    fn is_tls(&self) -> bool {
        match self {
            Server::Host { server_tls, .. } | Server::TcpProxy { server_tls, .. } => {
                server_tls.is_some()
            }
            Server::App(app) => app.server_tls.is_some(),
            Server::HttpProxy(proxy) => proxy.server_tls.is_some(),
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
            Server::Host {
                service,
                acme_tls,
                server_tls,
            } => ordinary_server_utils::Server::App {
                service: (**service).clone(),
                acme_tls: acme_tls.clone(),
                server_tls: server_tls.clone(),
                terminate_rx: None,
            },
            Server::App(wrapped_app) => ordinary_server_utils::Server::App {
                service: (*wrapped_app.app.app_service).clone(),
                acme_tls: wrapped_app.acme_tls.clone(),
                server_tls: wrapped_app.server_tls.clone(),
                terminate_rx: Some(wrapped_app.terminate_rx.clone()),
            },
            Server::HttpProxy(wrapped_proxy) => ordinary_server_utils::Server::HttpProxy {
                service: wrapped_proxy.service.clone(),
                acme_tls: wrapped_proxy.acme_tls.clone(),
                server_tls: wrapped_proxy.server_tls.clone(),
                terminate_rx: Some(wrapped_proxy.terminate_rx.clone()),
            },
            Server::TcpProxy {
                addr,
                acme_tls,
                server_tls,
                terminate_rx,
            } => ordinary_server_utils::Server::TcpProxy {
                addr: *addr,
                acme_tls: acme_tls.clone(),
                server_tls: server_tls.clone(),
                terminate_rx: Some(terminate_rx.clone()),
            },
        }
    }
}

pub struct Servers(tokio::sync::RwLock<FxHashMap<u16, HashMap<String, Server>>>);

impl UtilsServers for Servers {
    async fn server(&self, port: &u16, domain: &str) -> Option<ordinary_server_utils::Server> {
        let reader = self.0.read().await;

        let mut res = reader.get(port);

        if res.is_none() {
            res = reader.get(&0);
        }

        res.and_then(|map| map.get(domain))
            .map(Server::to_server_utils)
    }

    async fn port_fallback(&self, port: &u16) -> Option<ordinary_server_utils::Server> {
        let reader = self.0.read().await;

        let mut res = reader.get(port);

        if res.is_none() {
            res = reader.get(&0);
        }

        // todo: make fallback selection configurable
        res.and_then(|map| map.iter().next())
            .map(|(_, server)| server.to_server_utils())
    }

    async fn info(&self) -> String {
        use std::fmt::Write;

        let mut out = String::new();

        let reader = self.0.read().await;

        for (port, domains) in reader.iter() {
            let _ = write!(&mut out, "[{port}:");

            for (domain, _) in domains {
                let _ = write!(&mut out, "{domain},");
            }

            out.push(']');
        }

        out
    }
}

impl Servers {
    async fn insert(&self, port: u16, domains: &[String], server: &Server) {
        let incoming_server_is_tls = server.is_tls();

        let mut lock = self.0.write().await;

        if !incoming_server_is_tls && server.is_tcp_proxy() && lock.contains_key(&port) {
            tracing::error!("cannot have layer 4, non-TLS, TCP proxy on a shared port");
            return;
        }

        if let Some(map) = lock.get_mut(&port) {
            for existing_server in map.values() {
                if existing_server.is_tls() != incoming_server_is_tls {
                    tracing::error!("cannot have non-TLS and TLS servers running on the same port");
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

            lock.insert(port, map);
        }
    }

    async fn get_app(&self, domain: &str) -> Option<Arc<WrappedOrdinaryAppServer>> {
        let read = self.0.read().await;

        // todo: store apps in a map for O(1) lookup
        for servers in read.values() {
            for (d, server) in servers {
                if d == domain
                    && let Server::App(app) = server
                {
                    return Some(app.clone());
                }
            }
        }

        None
    }
}

#[expect(clippy::struct_excessive_bools)]
pub struct OrdinaryHostServerState {
    pub domain: String,
    pub app_domains: Arc<Vec<String>>,
    pub secure: bool,
    pub secure_cookies: bool,
    pub log_headers: bool,
    pub log_ips: bool,
    pub log_sizes: bool,
    pub auth: Arc<OrdinaryAuth>,
    pub storage: Arc<OrdinaryStorage>,
    pub servers: Arc<Servers>,
    pub host_dir: PathBuf,
    pub apps_dir: PathBuf,
    pub dbs: Dbs,
    pub dedicated_ports: bool,
    pub https_port: u16,
    pub http_port: u16,
    pub server_span: Span,
    pub monitor: Arc<Option<OrdinaryMonitorService>>,
    pub metrics: Arc<PrometheusHandle>,
    pub stored_logs: bool,
    pub limits_string: String,
    pub extensions_string: String,
    pub config: Arc<tokio::sync::RwLock<OrdinaryHostConfig>>,
    pub reqwest_client: reqwest::Client,
    pub oidc_http_client: ordinary_auth::oidc::reqwest::Client,

    pub signal_tx: Arc<RwLock<Option<Sender<()>>>>,
    pub close_rx: Arc<RwLock<Option<Receiver<()>>>>,

    pub privileged_domains: HashSet<String>,

    pub account_lock_manager: Arc<AccountLockManager>,

    pub danger_dns_no_verify: bool,
    pub oidc_redirect_url: String,
    pub oidc_loopback_redirect_url: String,

    pub dh_keypair: (StaticSecret, PublicKey),
}

impl OrdinaryHostServerState {
    async fn set_claims(&self, account_str: &str, invite_claims: &[u8]) {
        let mut builder = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
        let mut builder_vec = builder.start_vector();

        let system_claims_gap = builder_vec.start_vector();
        system_claims_gap.end_vector();

        if let Ok(invite_claims_root) = flexbuffers::Reader::get_root(invite_claims) {
            let invite_claims_vec = invite_claims_root.as_vector();

            for claim in &self.auth.config.access_token.claims {
                if claim.idx == 1 {
                    let domain = invite_claims_vec.idx(2).as_str();
                    let app_dir = self.apps_dir.join(domain);

                    // reserves the app dir so that future registrations with that domain fail
                    if let Err(err) = tokio::fs::create_dir_all(app_dir).await {
                        tracing::error!(%err, file = %file!(), line = %line!());
                    }

                    builder_vec.push(domain);
                } else if claim.idx == 2
                    && let Err(err) =
                        claim
                            .kind
                            .copy_to(&invite_claims_vec.idx(3), &mut builder_vec, None)
                {
                    tracing::error!(%err, file = %file!(), line = %line!());
                }
            }

            builder_vec.end_vector();

            if let Err(err) = self.auth.set_claims(account_str, builder.view()) {
                tracing::error!(%err, file = %file!(), line = %line!());
            }
        }
    }
}

pub struct OrdinaryHostServer {
    auth: Arc<OrdinaryAuth>,
    storage: Arc<OrdinaryStorage>,
    env: Arc<Environment>,
    config: OrdinaryHostConfig,
    servers: Arc<Servers>,
    host_dir: PathBuf,
    apps_dir: PathBuf,
    monitor: Arc<Option<OrdinaryMonitorService>>,
}

#[cfg(feature = "server")]
impl OrdinaryHostServer {
    #[expect(clippy::similar_names, clippy::too_many_arguments)]
    pub async fn init(
        domain: &str,
        password: &str,
        data_dir: impl AsRef<Path>,
        storage_size: usize,
        host_contacts: &[String],
        app_domains: &[String],
        privileged_domains: &Option<Vec<String>>,
        logger: Option<OrdinaryLogger>,
        log_sizes: bool,
    ) -> anyhow::Result<(String, Vec<u8>)> {
        let span = tracing::info_span!("ordinaryd", version = %*ORDINARYD_SEMVER, node = %*NODE_ID, pid = std::process::id());
        let span = span.in_scope(|| tracing::info_span!("init"));

        let span_clone = span.clone();

        let mut limits = OrdinaryHostLimits::default();
        if let Some(pd) = privileged_domains {
            pd.clone_into(&mut limits.privileged_domains);
        }
        limits.app_domains = app_domains.to_vec();

        async {
            let config = OrdinaryHostConfig {
                domain: domain.into(),
                contacts: Some(host_contacts.to_vec()),
                limits,
                console: true,
                invite_token_link: Some("/".to_string()),
                extensions: vec![],
                ..Default::default()
            };

            let config_file = serde_json::to_string_pretty(&config)?;
            let host_dir = data_dir.as_ref().join("hosts").join(&config.domain);

            let data_path = host_dir.join("data");

            if data_path.exists() {
                bail!("already initialized");
            }

            fs_err::create_dir_all(&host_dir)?;
            fs_err::write(host_dir.join(HOST_CONFIG_FILENAME), config_file)?;

            let host_server = OrdinaryHostServer::new(
                config,
                data_dir,
                storage_size,
                logger,
                log_sizes,
                Some(span_clone),
            )
            .await?;

            let mut input = domain.as_bytes().to_vec();
            input.extend_from_slice(b"root");

            let mut password_input = input.clone();
            password_input.extend_from_slice(password.as_bytes());

            let mut hasher = Sha256::new();
            hasher.update(&password_input);
            let password = hasher.finalize().to_vec();

            let invite_token = host_server
                .auth
                .host_create_invite_token(domain, "root", None)?;

            let (state, reg_start_req) =
                AuthClient::registration_start_req(&OrdinaryAccount::Internal("root"), &password)?;

            let checked_claims = host_server.auth.verify_invited_token(&invite_token)?;
            let reg_start_res = host_server.auth.registration_start(
                &reg_start_req,
                None,
                None,
                Some(checked_claims),
            )?;

            let (private_key, reg_finish_req) = AuthClient::registration_finish_req(
                &OrdinaryAccount::Internal("root"),
                &password,
                &state,
                &reg_start_res,
            )?;
            let (reg_finish_res, ..) =
                host_server
                    .auth
                    .registration_finish(&reg_finish_req, None, None)?;

            let (totp, _recovery_codes) = AuthClient::decrypt_totp_mfa(
                &reg_finish_res,
                private_key,
                domain.to_string(),
                "root".into(),
            )?;

            Ok((totp.to_url()?, totp.secret().to_vec()))
        }
        .instrument(span)
        .await
    }

    #[expect(clippy::too_many_lines, clippy::missing_panics_doc)]
    pub async fn new(
        config: OrdinaryHostConfig,
        data_dir: impl AsRef<Path>,
        storage_size: usize,
        logger: Option<OrdinaryLogger>,
        log_sizes: bool,
        parent_span: Option<Span>,
    ) -> anyhow::Result<OrdinaryHostServer> {
        let span = parent_span.unwrap_or(tracing::info_span!("ordinaryd", version = %*ORDINARYD_SEMVER, node = %*NODE_ID, pid = std::process::id()));
        let span = span.in_scope(|| tracing::info_span!("setup"));

        let host_dir = data_dir.as_ref().join("hosts").join(&config.domain);

        async {
            let data_path = host_dir.join("data");

            fs_err::create_dir_all(&data_path)?;

            let ps = page_size::get();

            // round up to full OS page
            let remainder = storage_size % ps;
            let mapsize = (storage_size - remainder) + ps;

            tracing::info!(mapsize = %bytesize::ByteSize(mapsize as u64).display().si_short());

            let env = Arc::new(unsafe {
                let mut env_builder = EnvBuilder::new()?;
                env_builder.set_maxreaders(126)?;
                env_builder.set_mapsize(mapsize)?;
                env_builder.set_maxdbs(14)?;
                env_builder.open(
                    match data_path.to_str() {
                        Some(v) => v,
                        None => bail!("data_path not a str"),
                    },
                    &(saferlmdb::open::Flags::NORDAHEAD
                        | saferlmdb::open::Flags::WRITEMAP
                        | saferlmdb::open::Flags::MAPASYNC),
                    0o600,
                )?
            });

            let keys_dir = host_dir.join("keys");
            fs_err::create_dir_all(&keys_dir)?;

            let auth_key_path = keys_dir.join("auth");

            let auth_key: [u8; 32] = if auth_key_path.exists() && auth_key_path.is_file() {
                let auth_key = fs_err::read(&auth_key_path)?;
                let auth_key: [u8; 32] = auth_key[..].try_into()?;
                auth_key
            } else {
                let mut auth_key = [0u8; 32];
                let mut rng = rand_chacha::ChaCha20Rng::try_from_rng(&mut SysRng)?;

                rng.fill_bytes(&mut auth_key[..]);

                let mut auth_key_file = fs_err::File::create(auth_key_path)?;
                auth_key_file.write_all(&auth_key)?;
                auth_key_file.flush()?;

                auth_key
            };

            let auth = Arc::new(OrdinaryAuth::new(
                config.domain.clone(),
                Some(AuthConfig {
                    password: PasswordConfig {
                        protocol: ordinary_config::PasswordProtocol::Opaque,
                    },
                    mfa: MfaConfig {
                        totp: TotpConfig {
                            template: None,
                            algorithm: ordinary_config::TotpAlgorithm::Sha1,
                        },
                    },
                    access_token: AccessTokenConfig {
                        claims: host_account_claims(),
                        ..AccessTokenConfig::default()
                    },
                    client_hash: ordinary_config::ClientPasswordHash::Sha256,
                    cookies_enabled: true,
                    invite: Some(InviteConfig {
                        // todo: make `InviteMode` configurable
                        mode: InviteMode::Root,
                        lifetime: 60 * 60 * 24,
                        clean_interval: (30, 90),
                        claims: Some(host_invite_claims()),
                    }),
                    ..Default::default()
                }),
                auth_key,
                env.clone(),
            )?);

            let storage_key_path = keys_dir.join("storage");

            let storage_key: [u8; 32] = if storage_key_path.exists() && storage_key_path.is_file() {
                let storage_key = fs_err::read(&storage_key_path)?;
                let storage_key: [u8; 32] = storage_key[..].try_into()?;
                storage_key
            } else {
                let mut storage_key = [0u8; 32];
                let mut rng = rand_chacha::ChaCha20Rng::try_from_rng(&mut SysRng)?;

                rng.fill_bytes(&mut storage_key[..]);

                let mut storage_key_file = fs_err::File::create(storage_key_path)?;
                storage_key_file.write_all(&storage_key)?;
                storage_key_file.flush()?;

                storage_key
            };

            let limits = OrdinaryHostLimits::default();

            let storage = Arc::new(
                OrdinaryStorage::new(
                    limits.storage.clone(),
                    vec![],
                    storage_key,
                    &env,
                    log_sizes,
                    None,
                    Some(host_dir.join("extensions")),
                )
                .await?,
            );

            let apps_dir = data_dir.as_ref().join("apps");
            fs_err::create_dir_all(&apps_dir)?;

            let monitor = Arc::new(logger.map(|logger| {
                OrdinaryMonitorService::new(logger).expect("failed to set up monitor service")
            }));

            Ok(OrdinaryHostServer {
                config,
                auth,
                storage,
                env,
                servers: Arc::new(Servers(tokio::sync::RwLock::new(FxHashMap::default()))),
                host_dir,
                apps_dir,
                monitor,
            })
        }
        .instrument(span)
        .await
    }
}
