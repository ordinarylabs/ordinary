mod ops;

use axum::http::{HeaderValue, Uri};
use axum::http::{Request, header};
use axum::response::Redirect;
use axum::{Extension, extract::ConnectInfo};
use hashbrown::HashMap;
use hyper::HeaderMap;
use hyper::body::Incoming;
use hyper_util::rt::{TokioExecutor, TokioIo};
use ordinary_app::server::App;
#[cfg(feature = "server")]
use ordinary_config::AdminLimits;
use ordinary_monitor::Manager;
use ordinary_storage::Storage;
use ordinary_storage::saferlmdb::{self, EnvBuilder, Environment};
use parking_lot::RwLock;
use rand_chacha::rand_core::RngCore;
use rand_chacha::rand_core::SeedableRng;
use sha2::{Digest, Sha256};
use std::any::Any;
use std::convert::Infallible;
use std::fs::File;
use std::io::Write;
use std::{fmt, process};
use tokio::net::TcpListener;
use tokio::net::TcpStream;
use tokio_rustls::LazyConfigAcceptor;
use tokio_rustls::StartHandshake;
use tower::Layer;

use axum::Router;
use axum::http::HeaderName;
use axum::response::Response;
use axum::routing::{get, put};

use axum::http::StatusCode;
use tower_http::classify::ServerErrorsFailureClass;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use uuid::Uuid;

use std::net::SocketAddr;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;

use rustls_acme::is_tls_alpn_challenge;
use rustls_acme::{AcmeConfig, caches::DirCache};
use tokio::io::AsyncWriteExt;
use tokio_rustls::rustls::crypto::aws_lc_rs;
use tokio_rustls::{
    TlsAcceptor,
    rustls::ServerConfig,
    rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
};
use tokio_stream::StreamExt;
use tower::{Service, ServiceBuilder};
use tower_http::compression::CompressionLayer;
use tower_http::decompression::RequestDecompressionLayer;
use tower_http::trace::TraceLayer;
use tracing::Span;

use ordinary_auth::{Auth, AuthClient};
use serde::{Deserialize, Serialize};

use std::fs;

use crate::{admin_account_claims, admin_invite_claims};
use base64::{Engine as B64Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use bytes::Bytes;
use http_body_util;
use http_body_util::Full;
use ordinary_config::{
    AccessTokenConfig, AppConfig, AuthConfig, HmacTokenAlgorithm, InviteConfig, InviteMode,
    MfaConfig, PasswordConfig, RefreshTokenConfig, SignedTokenAlgorithm, TotpConfig,
};
use std::error::Error;
use std::fmt::Display;
use tokio_rustls::rustls::server::Acceptor;
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::timeout::TimeoutLayer;

const X_FORWARDED_HOST_HEADER_KEY: &str = "X-Forwarded-Host";

fn get_host(headers: &HeaderMap, uri: &Uri) -> Option<String> {
    if let Some(forwarded_values) = headers.get(header::FORWARDED)
        && let Ok(forwarded_values_str) = forwarded_values.to_str()
        && let Some(first_value) = forwarded_values_str.split(',').next()
        && let Some(host) = first_value.split(';').find_map(|pair| {
            let (key, value) = pair.split_once('=')?;
            key.trim()
                .eq_ignore_ascii_case("host")
                .then(|| value.trim().trim_matches('"'))
        })
    {
        return Some(host.to_owned());
    }

    if let Some(host) = headers
        .get(X_FORWARDED_HOST_HEADER_KEY)
        .and_then(|host| host.to_str().ok())
    {
        return Some(host.to_owned());
    }

    if let Some(host) = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok())
    {
        return Some(host.to_owned());
    }

    if let Some(authority) = uri.authority() {
        return authority.as_str().rsplit('@').next().map(ToOwned::to_owned);
    }

    None
}

#[allow(clippy::needless_pass_by_value)]
fn response_for_panic(_: Box<dyn Any + Send + 'static>) -> Response<Full<Bytes>> {
    #[allow(clippy::declare_interior_mutable_const)]
    const TEXT_PLAIN: HeaderValue = HeaderValue::from_static("text/plain; charset=utf-8");

    let mut res = Response::new(Full::new(Bytes::from_static(b"500 Internal Server Error")));

    *res.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
    res.headers_mut().insert(header::CONTENT_TYPE, TEXT_PLAIN);

    res
}

/// "admin" 0 | "read" 1 | "write" 2 | "update" 3 | "upload" 4 | "install" 5 | "deploy" 6 | "bridge" 7 | "kill" 8 | "erase" 9
pub fn check_ordinary_auth(
    state: &ServerState,
    headers: &HeaderMap,
    permission: u8,
    domain: &str,
) -> Result<String, StatusCode> {
    if let Some(auth_header) = headers.get("authorization")
        && let Ok(str_val) = auth_header.to_str()
        && let Some(b64_token) = str_val.strip_prefix("Bearer ")
        && let Ok(token) = b64.decode(b64_token)
    {
        match state.auth.verify_access_token(&token) {
            Ok((account, claims)) => {
                let span = tracing::info_span!("permission", account);

                span.in_scope(|| {
                    if account == "root" {
                        return Ok(account.to_string());
                    }

                    if domain == "root" {
                        tracing::error!("root-only operation disallowed");
                        return Err(StatusCode::UNAUTHORIZED);
                    }

                    let check_domain = claims.idx(1).as_str();

                    if check_domain != domain {
                        tracing::error!(domain, "token domain '{check_domain}' does not match");
                        return Err(StatusCode::UNAUTHORIZED);
                    }

                    let permissions = claims.idx(2).as_vector();

                    for claim_permission in &permissions {
                        if claim_permission.as_u8() == 0 || claim_permission.as_u8() == permission {
                            tracing::info!(
                                role = match claim_permission.as_u8() {
                                    0 => "admin",
                                    1 => "read",
                                    2 => "write",
                                    3 => "update",
                                    4 => "upload",
                                    5 => "install",
                                    6 => "deploy",
                                    7 => "bridge",
                                    8 => "kill",
                                    9 => "erase",
                                    _ => "invalid",
                                },
                                "granted"
                            );

                            return Ok(account.to_string());
                        }
                    }

                    tracing::error!(
                        permission = match permission {
                            0 => "admin",
                            1 => "read",
                            2 => "write",
                            3 => "update",
                            4 => "upload",
                            5 => "install",
                            6 => "deploy",
                            7 => "bridge",
                            8 => "kill",
                            9 => "erase",
                            _ => "invalid",
                        },
                        "not in token permissions"
                    );
                    Err(StatusCode::UNAUTHORIZED)
                })
            }
            Err(err) => {
                tracing::error!(%err, "access denied");
                Err(StatusCode::UNAUTHORIZED)
            }
        }
    } else {
        tracing::error!("invalid token");
        Err(StatusCode::UNAUTHORIZED)
    }
}

struct LatencyDisplay(f64);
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
const REQUEST_ID_HEADER: &str = "x-request-id";
const REDACTED: &str = "REDACTED";

fn rustls_server_config(
    key: impl AsRef<Path>,
    cert: impl AsRef<Path>,
) -> Result<Arc<ServerConfig>, Box<dyn Error>> {
    let key = PrivateKeyDer::from_pem_file(key)?;

    let certs = CertificateDer::pem_file_iter(cert)?.flatten().collect();

    let mut config = ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)?;

    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];

    Ok(Arc::new(config))
}

pub struct WrappedApp {
    port: u16,
    app: Arc<App>,
    kill_tx: tokio::sync::broadcast::Sender<()>,
    stream_tx: tokio::sync::mpsc::UnboundedSender<(StartHandshake<TcpStream>, SocketAddr, Span)>,
}

type Dbs = HashMap<String, (Arc<Environment>, Arc<Auth>, Arc<Storage>)>;

#[allow(clippy::struct_excessive_bools)]
pub struct ServerState {
    pub domain: String,
    pub secure: bool,
    pub secure_cookies: bool,
    pub log_headers: bool,
    pub log_ips: bool,
    pub log_size: bool,
    pub auth: Arc<Auth>,
    pub apps: Arc<RwLock<HashMap<String, WrappedApp>>>,
    pub apps_dir: PathBuf,
    pub dbs: Arc<Mutex<Dbs>>,
    pub env_name: String,
    pub provision_mode: Option<ProvisionMode>,
    pub dedicated_ports: bool,
    pub server_span: Span,
    pub log_manager: Arc<Manager>,
    pub log_index: bool,
    pub limits: String,
    pub config: AdminConfig,
}

#[derive(PartialEq, Clone)]
pub enum ProvisionMode {
    Localhost,
    Staging,
    Production,
}

pub enum SecurityMode<T: AsRef<Path>> {
    Insecure,
    Secure(T, ProvisionMode),
}

pub struct Admin {
    auth: Arc<Auth>,
    _env: Arc<Environment>,
    config: AdminConfig,
    apps: Arc<RwLock<HashMap<String, WrappedApp>>>,
    apps_dir: PathBuf,
    log_manager: Arc<Manager>,
}

#[cfg(feature = "server")]
#[derive(Deserialize, Serialize, Clone)]
pub struct AdminConfig {
    env_name: String,
    limits: AdminLimits,
}

#[cfg(feature = "server")]
impl Admin {
    #[allow(clippy::similar_names)]
    pub fn init(
        env_name: &str,
        domain: &str,
        password: &str,
        base_dir_path: impl AsRef<Path>,
        storage_size: usize,
        log_manager: Arc<Manager>,
    ) -> Result<(String, Vec<u8>), Box<dyn Error>> {
        let span = tracing::info_span!("init", env = env_name, pid = process::id());

        span.in_scope(|| {
            let config = AdminConfig {
                env_name: env_name.to_string(),
                limits: AdminLimits::default(),
            };
            let config_file = serde_json::to_string(&config)?;

            let environment_dir_path = base_dir_path.as_ref().join("environments").join(env_name);
            let data_path = environment_dir_path.join("data");

            if data_path.exists() {
                return Err("environment already initialized".into());
            }

            fs::write(environment_dir_path.join("config.json"), config_file)?;

            let admin = Admin::new(env_name, domain, base_dir_path, storage_size, log_manager)?;

            let mut input = domain.as_bytes().to_vec();
            input.extend_from_slice(b"root");

            let mut password_input = input.clone();
            password_input.extend_from_slice(password.as_bytes());

            let mut hasher = Sha256::new();
            hasher.update(&password_input);
            let password = hasher.finalize().to_vec();

            let invite_token = admin.auth.admin_invite_get(domain, "root", None)?;

            let (state, reg_start_req) =
                AuthClient::registration_start_req(b"root", &password, Some(invite_token))?;
            let reg_start_res = admin.auth.registration_start(reg_start_req, None, None)?;

            let (private_key, reg_finish_req) =
                AuthClient::registration_finish_req(b"root", &password, &state, &reg_start_res)?;
            let (reg_finish_res, ..) = admin.auth.registration_finish(reg_finish_req, None)?;

            let (totp, _recovery_codes) = AuthClient::decrypt_totp_mfa(
                &reg_finish_res,
                private_key,
                env_name.to_string(),
                "root".into(),
            )?;

            Ok((totp.get_url(), totp.secret))
        })
    }

    pub fn new(
        env_name: &str,
        domain: &str,
        base_dir_path: impl AsRef<Path>,
        storage_size: usize,
        log_manager: Arc<Manager>,
    ) -> Result<Admin, Box<dyn Error>> {
        use ordinary_config::{HmacTokenConfig, SignedTokenConfig};

        let span = tracing::info_span!("setup", env = env_name, pid = process::id());

        span.in_scope(|| {
            let environment_dir_path = base_dir_path.as_ref().join("environments").join(env_name);

            let config: AdminConfig = serde_json::from_str(&fs::read_to_string(
                environment_dir_path.join("config.json"),
            )?)?;

            let data_path = environment_dir_path.join("data");

            fs::create_dir_all(&data_path)?;

            let ps = page_size::get();

            // round up to full OS page
            let remainder = storage_size % ps;
            let mapsize = (storage_size - remainder) + ps;

            tracing::info!(mapsize = %bytesize::ByteSize(mapsize as u64));

            let env = Arc::new(unsafe {
                let mut env_builder = EnvBuilder::new()?;
                env_builder.set_maxreaders(126)?;
                env_builder.set_mapsize(mapsize)?;
                env_builder.set_maxdbs(13)?;
                env_builder.open(
                    match data_path.to_str() {
                        Some(v) => v,
                        None => return Err("data_path not a str".into()),
                    },
                    &saferlmdb::open::Flags::empty(),
                    0o600,
                )?
            });

            let keys_dir = environment_dir_path.join("keys");
            fs::create_dir_all(&keys_dir)?;

            let auth_key_path = keys_dir.join("auth");

            let auth_key: [u8; 32] = if auth_key_path.exists() && auth_key_path.is_file() {
                let auth_key = fs::read(&auth_key_path)?;
                let auth_key: [u8; 32] = auth_key[..].try_into()?;
                auth_key
            } else {
                let mut auth_key = [0u8; 32];
                let mut rng = rand_chacha::ChaCha20Rng::from_os_rng();

                rng.fill_bytes(&mut auth_key[..]);

                let mut auth_key_file = File::create(auth_key_path)?;
                auth_key_file.write_all(&auth_key)?;

                auth_key
            };

            let auth = Arc::new(Auth::new(
                domain.into(),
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
                    hmac_token: HmacTokenConfig {
                        algorithm: HmacTokenAlgorithm::HmacBlake2b256,
                        rotation: 60 * 60 * 24 * 7,
                    },
                    signed_token: SignedTokenConfig {
                        algorithm: SignedTokenAlgorithm::DsaEd25519,
                        rotation: 60 * 60 * 24 * 30,
                    },
                    refresh_token: RefreshTokenConfig {
                        lifetime: 60 * 60 * 24 * 7,
                    },
                    access_token: AccessTokenConfig {
                        lifetime: 60 * 60 * 24,
                        claims: admin_account_claims(),
                    },
                    client_hash: ordinary_config::ClientPasswordHash::Sha256,
                    cookies_enabled: true,
                    invite: Some(InviteConfig {
                        mode: InviteMode::Viral,
                        lifetime: 60 * 60 * 24,
                        clean_interval: (30, 90),
                        claims: Some(admin_invite_claims()),
                    }),
                }),
                auth_key,
                env.clone(),
            )?);

            let apps_dir = environment_dir_path.join("apps");
            fs::create_dir_all(&apps_dir)?;

            Ok(Admin {
                config,
                auth,
                _env: env,
                apps: Arc::new(RwLock::new(HashMap::new())),
                apps_dir,
                log_manager,
            })
        })
    }

    #[allow(
        clippy::too_many_arguments,
        clippy::fn_params_excessive_bools,
        clippy::too_many_lines
    )]
    pub async fn start<P>(
        &self,
        server_span: Span,
        mode: SecurityMode<P>,
        listener: TcpListener,
        secure_cookies: bool,
        log_headers: bool,
        log_ips: bool,
        log_size: bool,
        admin_domain: String,
        admin_contacts: Vec<String>,
        redirect_listener: Option<TcpListener>,
        dedicated_ports: bool,
        log_index: bool,
    ) -> Result<(), Box<dyn Error>>
    where
        P: AsRef<Path>,
    {
        use axum::extract::State;

        let start_span = tracing::info_span!(
            "start",
            env = &self.config.env_name,
            pid = process::id(),
            domain = admin_domain
        );

        let server_span_clone = server_span.clone();
        let server_span_clone2 = server_span.clone();
        let server_span_clone3 = server_span.clone();

        let admin_domain_clone = admin_domain.clone();

        let limits = serde_json::to_string(&self.config.limits)?;

        let state = start_span.in_scope(|| {
            Arc::new(ServerState {
                domain: admin_domain.clone(),
                secure: !matches!(mode, SecurityMode::Insecure),
                secure_cookies,
                log_headers,
                log_ips,
                log_size,
                auth: self.auth.clone(),
                apps: self.apps.clone(),
                apps_dir: self.apps_dir.clone(),
                dbs: Arc::new(Mutex::new(HashMap::new())),
                env_name: self.config.env_name.clone(),
                provision_mode: match &mode {
                    SecurityMode::Insecure => None,
                    SecurityMode::Secure(_, provision) => Some(provision.clone()),
                },
                dedicated_ports,
                server_span: server_span.clone(),
                log_manager: self.log_manager.clone(),
                log_index,
                limits,
                config: self.config.clone(),
            })
        });

        let state_clone = state.clone();

        let Ok(shared_rt) = tokio::runtime::Handle::try_current() else {
            return Err("failed to get shared runtime".into());
        };

        server_span.in_scope(|| -> Result<(), Box<dyn Error>> {
            let mut apps = state_clone.apps.write();

            for entry in fs::read_dir(&self.apps_dir)?.flatten() {
                let config_path = entry.path().join("config.json");

                match fs::read_to_string(&config_path) {
                    Ok(config_str) => match serde_json::from_str::<AppConfig>(&config_str) {
                        Ok(config) => {
                            let domain = config.domain.clone();
                            let app_span = tracing::info_span!("app", domain);

                            match ops::app::dbs(&state_clone, &config, &entry.path(), Some(app_span.clone())) {
                                Ok((auth, storage)) => {
                                    match ops::app::start(
                                        &state_clone,
                                        &config,
                                        auth,
                                        storage,
                                        match state_clone
                                            .provision_mode
                                            .as_ref()
                                            .unwrap_or(&ProvisionMode::Localhost)
                                        {
                                            ProvisionMode::Localhost => {
                                                ordinary_app::server::ProvisionMode::Localhost
                                            }
                                            ProvisionMode::Staging => {
                                                ordinary_app::server::ProvisionMode::Staging
                                            }
                                            ProvisionMode::Production => {
                                                ordinary_app::server::ProvisionMode::Production
                                            }
                                        },
                                        entry.path().join("certs"),
                                        shared_rt.clone(),
                                        Some(app_span),
                                    ) {
                                        Ok((port, app, kill_tx, stream_tx)) => {
                                            apps.insert(
                                                domain,
                                                WrappedApp {
                                                    port,
                                                    app,
                                                    kill_tx,
                                                    stream_tx,
                                                },
                                            );
                                        }
                                        Err(err) => {
                                            tracing::error!(%err, domain, "failed to start app");
                                        }
                                    }
                                }
                                Err(err) => {
                                    tracing::error!(%err, domain, "failed to init dbs");
                                }
                            }
                        }
                        Err(err) => {
                            if let Some(path_str) = config_path.to_str() {
                                tracing::error!(%err, path = path_str, "failed to parse config file");
                            } else {
                                tracing::error!(%err, "failed to parse config file");
                            }
                        }
                    },
                    Err(err) => {
                        if let Some(path_str) = config_path.to_str() {
                            tracing::error!(%err, path = path_str, "failed to read config file");
                        } else {
                            tracing::error!(%err, "failed to read config file");
                        }
                    }
                }
            }

            Ok(())
        })?;

        let request_id = HeaderName::from_static(REQUEST_ID_HEADER);

        let service = Router::new()
            .route("/", get(|| async { (StatusCode::OK, "hello admin!") }))
            // auth ops
            .route("/registration_start", put(ops::auth::registration_start))
            .route("/registration_finish", put(ops::auth::registration_finish))
            .route("/login_start", put(ops::auth::login_start))
            .route("/login_finish", put(ops::auth::login_finish))
            .route("/access_get", put(ops::auth::access_get))
            .route("/logout", put(ops::auth::logout))
            // reset password
            .route(
                "/reset_password_login_start",
                put(ops::auth::password_reset_login_start),
            )
            .route(
                "/reset_password_login_finish",
                put(ops::auth::password_reset_login_finish),
            )
            .route(
                "/reset_password_registration_start",
                put(ops::auth::password_reset_registration_start),
            )
            .route(
                "/reset_password_registration_finish",
                put(ops::auth::password_reset_registration_finish),
            )
            // forgot password
            .route(
                "/forgot_password_start",
                put(ops::auth::password_forgot_start),
            )
            .route(
                "/forgot_password_finish",
                put(ops::auth::password_forgot_finish),
            )
            // reset totp mfa
            .route(
                "/reset_totp_mfa_start",
                put(ops::auth::mfa_reset_totp_start),
            )
            .route(
                "/reset_totp_mfa_finish",
                put(ops::auth::mfa_reset_totp_finish),
            )
            // lost totp mfa
            .route("/lost_totp_mfa_start", put(ops::auth::mfa_lost_totp_start))
            .route(
                "/lost_totp_mfa_finish",
                put(ops::auth::mfa_lost_totp_finish),
            )
            // delete account
            .route(
                "/delete_account_start",
                put(ops::auth::account_delete_start),
            )
            .route(
                "/delete_account_finish",
                put(ops::auth::account_delete_finish),
            )
            // reset recovery codes
            .route(
                "/reset_recovery_codes_start",
                put(ops::auth::recovery_reset_codes_start),
            )
            .route(
                "/reset_recovery_codes_finish",
                put(ops::auth::recovery_reset_codes_finish),
            )
            // root ops
            .route("/root_list_apps", put(ops::app::list))
            .route("/root/logs", put(ops::logs::root))
            // admin ops
            .route("/admin_account_invite/{domain}", put(ops::account::invite))
            .route("/admin_accounts_list/{domain}", put(ops::account::list))
            .route("/admin_account_delete/{domain}", put(ops::account::delete))
            // app ops
            .route("/app_deploy", put(ops::app::deploy))
            .route("/app_patch", put(ops::app::patch))
            .route("/app_migrate", put(ops::app::migrate))
            .route("/app_bridge", put(ops::app::bridge))
            .route("/app_kill/{domain}", put(ops::app::kill))
            .route("/app_erase/{domain}", put(ops::app::erase))
            .route("/app_account_invite/{domain}", put(ops::app::invite))
            .route("/app_accounts_list/{domain}", get(ops::app::accounts_list))
            .route("/app_items_list/{domain}/{idx}", get(ops::app::items_list))
            .route("/app/logs", get(ops::logs::app))
            // assets ops
            .route("/assets_write/{domain}/{*path}", put(ops::assets::write))
            // template ops
            .route(
                "/template_upload/{domain}/{*path}",
                put(ops::template::upload),
            )
            // action ops
            .route(
                "/action_install/{domain}/{*path}",
                put(ops::action::install),
            )
            // content ops
            .route("/content_update/{domain}", put(ops::content::update))
            .route(
                "/.ordinary/limits",
                get(|State(state): State<Arc<ServerState>>| async move {
                    (
                        StatusCode::OK,
                        [("content-type", "application/json")],
                        state.limits.clone(),
                    )
                }),
            )
            .fallback(|| async { (StatusCode::NOT_FOUND, "404 not found") })
            .with_state(state.clone())
            .layer(
                ServiceBuilder::new()
                    .layer(CatchPanicLayer::custom(response_for_panic))
                    .layer(RequestDecompressionLayer::new())
                    .layer(CompressionLayer::new()),
            )
            .layer(
                ServiceBuilder::new()
                    .layer(SetRequestIdLayer::new(request_id.clone(), MakeRequestUuid))
                    .layer(
                        TraceLayer::new_for_http()
                            .make_span_with(move |req: &Request<_>| {
                                let request_id = req.headers().get(REQUEST_ID_HEADER);

                                let ip = log_ips.then(|| {
                                    req.extensions()
                                        .get::<ConnectInfo<SocketAddr>>()
                                        .map(|addr| tracing::field::display(addr.ip()))
                                });

                                let query = req.uri().query().map(tracing::field::display);

                                server_span_clone.in_scope(|| match request_id {
                                    Some(rid) => {
                                        tracing::info_span!(
                                            "admin",
                                            domain = &admin_domain_clone,
                                            id = rid
                                                .to_str()
                                                .unwrap_or(Uuid::new_v4().to_string().as_str()),
                                            ip,
                                            path = req.uri().path(),
                                            query,
                                        )
                                    }
                                    None => {
                                        tracing::info_span!(
                                            "admin",
                                            domain = &admin_domain_clone,
                                            id = %Uuid::new_v4(),
                                            ip,
                                            path = req.uri().path(),
                                            query,
                                        )
                                    }
                                })
                            })
                            .on_request(move |req: &Request<_>, _: &Span| {
                                let headers = log_headers.then(|| {
                                    let mut log_headers = req.headers().clone();

                                    if log_headers.contains_key("authorization") {
                                        log_headers.insert(
                                            "authorization",
                                            HeaderValue::from_static(REDACTED),
                                        );
                                    }

                                    if log_headers.contains_key("proxy-authorization") {
                                        log_headers.insert(
                                            "proxy-authorization",
                                            HeaderValue::from_static(REDACTED),
                                        );
                                    }

                                    if log_headers.contains_key("cookie") {
                                        log_headers
                                            .insert("cookie", HeaderValue::from_static(REDACTED));
                                    }

                                    tracing::field::debug(log_headers)
                                });

                                tracing::info!(
                                    version = ?req.version(),
                                    method = %req.method(),
                                    headers,
                                    "req"
                                );
                            })
                            .on_response(move |res: &Response<_>, latency: Duration, _: &Span| {
                                let headers = log_headers.then(|| {
                                    let mut log_headers = res.headers().clone();

                                    if log_headers.contains_key("set-cookie") {
                                        log_headers.insert(
                                            "set-cookie",
                                            HeaderValue::from_static(REDACTED),
                                        );
                                    }

                                    tracing::field::debug(log_headers)
                                });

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
                    .layer(PropagateRequestIdLayer::new(request_id))
                    .layer(SetResponseHeaderLayer::if_not_present(
                        header::SERVER,
                        HeaderValue::from_static("Ordinary"),
                    )),
            );

        if let Some(listener) = redirect_listener {
            let admin_domain = admin_domain.clone();

            let request_id_header = HeaderName::from_static(REQUEST_ID_HEADER);

            let local_addr = listener.local_addr()?;

            tokio::spawn(async move {
                use axum::extract::State;

                let span = server_span_clone3;

                span.in_scope(|| tracing::info!("listening on {}", local_addr));

                let service = get(
                    async move |uri: Uri,
                                headers: HeaderMap,
                                State(state): State<Arc<ServerState>>|
                                -> Result<Redirect, StatusCode> {
                        // todo: handle localhost redirecting

                        if let Some(host) = get_host(&headers, &uri) {
                            if host == admin_domain {
                                tracing::warn!(host, "redirecting");
                                Ok(Redirect::permanent(&format!(
                                    "https://{admin_domain}{}",
                                    uri.path()
                                )))
                            } else {
                                let apps = state.apps.read();

                                match apps.get(&host) {
                                    Some(app) => Ok(Redirect::permanent(&format!(
                                        "https://{}{}",
                                        app.app.config.domain,
                                        uri.path()
                                    ))),
                                    None => Err(StatusCode::NOT_FOUND),
                                }
                            }
                        } else {
                            Err(StatusCode::NOT_FOUND)
                        }
                    },
                )
                .with_state(state)
                .layer::<_, Infallible>(
                    ServiceBuilder::new()
                        .layer(SetRequestIdLayer::new(
                            request_id_header.clone(),
                            MakeRequestUuid,
                        ))
                        .layer(
                            TraceLayer::new_for_http()
                                .make_span_with(move |req: &Request<_>| {
                                    let request_id = req.headers().get(REQUEST_ID_HEADER);

                                    let host = get_host(req.headers(), req.uri())
                                        .map(tracing::field::display);

                                    let ip = log_ips.then(|| {
                                        req.extensions()
                                            .get::<ConnectInfo<SocketAddr>>()
                                            .map(|addr| tracing::field::display(addr.ip()))
                                    });

                                    let query = req.uri().query().map(tracing::field::display);

                                    span.in_scope(|| match request_id {
                                        Some(rid) => {
                                            tracing::warn_span!(
                                                "redirect",
                                                host,
                                                id = rid
                                                    .to_str()
                                                    .unwrap_or(Uuid::new_v4().to_string().as_str()),
                                                ip,
                                                path = req.uri().path(),
                                                query,
                                            )
                                        }
                                        None => {
                                            tracing::warn_span!(
                                                "redirect",
                                                host,
                                                id = %Uuid::new_v4(),
                                                ip,
                                                path = req.uri().path(),
                                                query,
                                            )
                                        }
                                    })
                                })
                                .on_request(move |req: &Request<_>, _: &Span| {
                                    let headers = log_headers.then(|| {
                                        let mut log_headers = req.headers().clone();

                                        if log_headers.contains_key("authorization") {
                                            log_headers.insert(
                                                "authorization",
                                                HeaderValue::from_static(REDACTED),
                                            );
                                        }

                                        if log_headers.contains_key("proxy-authorization") {
                                            log_headers.insert(
                                                "proxy-authorization",
                                                HeaderValue::from_static(REDACTED),
                                            );
                                        }

                                        if log_headers.contains_key("cookie") {
                                            log_headers.insert(
                                                "cookie",
                                                HeaderValue::from_static(REDACTED),
                                            );
                                        }

                                        tracing::field::debug(log_headers)
                                    });

                                    tracing::warn!(
                                        version = ?req.version(),
                                        method = %req.method(),
                                        headers,
                                        "req"
                                    );
                                })
                                .on_response(
                                    move |res: &Response<_>, latency: Duration, _: &Span| {
                                        let headers = log_headers.then(|| {
                                            let mut log_headers = res.headers().clone();

                                            if log_headers.contains_key("set-cookie") {
                                                log_headers.insert(
                                                    "set-cookie",
                                                    HeaderValue::from_static(REDACTED),
                                                );
                                            }

                                            tracing::field::debug(log_headers)
                                        });

                                        let status = res.status().as_u16();
                                        let latency = LatencyDisplay(latency.as_nanos() as f64);

                                        if status >= 500 {
                                            tracing::error!(status, headers, %latency, "res");
                                        } else if status >= 400 {
                                            tracing::warn!(status, headers, %latency, "res");
                                        } else {
                                            tracing::info!(status, headers, %latency, "res");
                                        }
                                    },
                                )
                                .on_failure(
                                    |error: ServerErrorsFailureClass, _: Duration, _: &Span| {
                                        tracing::error!(
                                            err = %error,
                                            "fail"
                                        );
                                    },
                                ),
                        )
                        .layer(TimeoutLayer::with_status_code(
                            StatusCode::REQUEST_TIMEOUT,
                            Duration::from_secs(5),
                        ))
                        .layer(PropagateRequestIdLayer::new(request_id_header))
                        .layer(SetResponseHeaderLayer::if_not_present(
                            header::SERVER,
                            HeaderValue::from_static("Ordinary"),
                        )),
                );

                if let Err(err) = axum::serve(
                    listener,
                    service.into_make_service_with_connect_info::<SocketAddr>(),
                )
                .await
                {
                    tracing::error!(%err, "server closed");
                }
            });
        }

        let local_addr = listener.local_addr()?;

        let span = server_span_clone2;

        match mode {
            SecurityMode::Insecure => {
                span.in_scope(|| {
                    tracing::info!(provision = "none", "listening on {}", local_addr);
                });

                axum::serve(
                    listener,
                    service.into_make_service_with_connect_info::<SocketAddr>(),
                )
                .await?;
            }
            SecurityMode::Secure(cert_dir_path, provision) => match provision {
                ProvisionMode::Localhost => {
                    let cert_dir_path = cert_dir_path.as_ref();

                    ordinary_certs::generate_self_signed_localhost_certs(cert_dir_path)?;

                    let rustls_config = rustls_server_config(
                        cert_dir_path.join("key.pem"),
                        cert_dir_path.join("crt.pem"),
                    )?;
                    let tls_acceptor = TlsAcceptor::from(rustls_config);

                    span.in_scope(|| {
                        tracing::info!(provision = "localhost", "listening on {}", local_addr);
                    });

                    loop {
                        let tower_service = service.clone();
                        let tls_acceptor = tls_acceptor.clone();

                        let (cnx, addr) = listener.accept().await?;

                        let span = span.clone();

                        tokio::spawn(async move {
                            let Ok(stream) = tls_acceptor.accept(cnx).await else {
                                if log_ips {
                                    span.in_scope(|| {
                                        tracing::warn!(ip = %addr.ip(), port = addr.port(), "accept");
                                    });
                                } else {
                                    span.in_scope(|| {
                                        tracing::warn!("accept");
                                    });
                                }

                                return;
                            };

                            let stream = TokioIo::new(stream);

                            let hyper_service =
                                hyper::service::service_fn(move |request: Request<Incoming>| {
                                    let mut tower_service =
                                        Extension(ConnectInfo(addr)).layer(tower_service.clone());
                                    tower_service.call(request)
                                });

                            let ret =
                                hyper_util::server::conn::auto::Builder::new(TokioExecutor::new())
                                    .serve_connection_with_upgrades(stream, hyper_service)
                                    .await;

                            if let Err(err) = ret {
                                span.in_scope(|| {
                                    if log_ips {
                                        tracing::warn!(ip = %addr.ip(), port = addr.port(), %err, "connection");
                                    } else {
                                        tracing::warn!(%err, "connection");
                                    }
                                });
                            }
                        });
                    }
                }
                ProvisionMode::Staging | ProvisionMode::Production => {
                    let contacts = admin_contacts
                        .iter()
                        .map(|c| format!("mailto:{c}"))
                        .collect::<Vec<String>>();

                    let cache_path = Path::new(cert_dir_path.as_ref()).join("cache");

                    let mut state = AcmeConfig::new([&admin_domain])
                        .contact(contacts)
                        .cache_option(Some(DirCache::new(cache_path)))
                        .directory_lets_encrypt(provision == ProvisionMode::Production)
                        .state();

                    let challenge_rustls_config = state.challenge_rustls_config();
                    let mut default_rustls_config = ServerConfig::builder_with_provider(Arc::new(
                        aws_lc_rs::default_provider(),
                    ))
                    .with_safe_default_protocol_versions()?
                    .with_no_client_auth()
                    .with_cert_resolver(state.resolver());

                    default_rustls_config.alpn_protocols =
                        vec![b"h2".to_vec(), b"http/1.1".to_vec()];

                    let default_rustls_config = Arc::new(default_rustls_config);

                    let admin_domain_clone = admin_domain.clone();
                    let span_clone = span.clone();

                    let provision_str = match provision {
                        ProvisionMode::Production => "production",
                        ProvisionMode::Staging => "staging",
                        _ => unreachable!(),
                    };

                    let acme_span = span_clone.in_scope(|| {
                        tracing::info_span!(
                            "acme",
                            domain = admin_domain_clone,
                            provision = provision_str
                        )
                    });

                    let acme_span_clone = acme_span.clone();
                    tokio::spawn(async move {
                        loop {
                            match match state.next().await {
                                Some(v) => v,
                                None => break,
                            } {
                                Ok(evt) => acme_span_clone.in_scope(|| tracing::info!(?evt)),
                                Err(err) => acme_span_clone.in_scope(|| tracing::error!(?err)),
                            }
                        }
                    });

                    span.in_scope(|| {
                        tracing::info!(provision = provision_str, "listening on {}", local_addr);
                    });

                    let admin_domain = Arc::new(admin_domain);

                    loop {
                        let tower_service = service.clone();

                        let (cnx, addr) = listener.accept().await?;

                        let span = span.clone();
                        let acme_span = acme_span.clone();

                        let challenge_rustls_config = challenge_rustls_config.clone();
                        let default_rustls_config = default_rustls_config.clone();

                        let admin_domain = admin_domain.clone();
                        let apps = self.apps.clone();

                        tokio::spawn(async move {
                            let start_handshake = match LazyConfigAcceptor::new(
                                Acceptor::default(),
                                cnx,
                            )
                            .await
                            {
                                Ok(sh) => sh,
                                Err(err) => {
                                    if log_ips {
                                        span.in_scope(|| tracing::error!(%err, ip = %addr.ip(), port = addr.port(), "acceptor"));
                                    } else {
                                        span.in_scope(|| tracing::error!(%err, "acceptor"));
                                    }

                                    return;
                                }
                            };

                            if let Some(sni) = start_handshake.client_hello().server_name() {
                                let tls_span = span.in_scope(|| {
                                    if log_ips {
                                        tracing::info_span!("tls", sni, ip = %addr.ip(), port = addr.port())
                                    } else {
                                        tracing::info_span!("tls", sni)
                                    }
                                });

                                if sni == *admin_domain {
                                    if is_tls_alpn_challenge(&start_handshake.client_hello()) {
                                        acme_span
                                            .in_scope(|| tracing::info!("TLS-ALPN-01 validation"));

                                        match start_handshake
                                            .into_stream(challenge_rustls_config)
                                            .await
                                        {
                                            Ok(mut tls) => match tls.shutdown().await {
                                                Ok(()) => {}
                                                Err(err) => tls_span
                                                    .in_scope(|| tracing::error!(%err, "shutdown")),
                                            },
                                            Err(err) => {
                                                tls_span
                                                    .in_scope(|| tracing::error!(%err, "stream"));
                                            }
                                        }
                                    } else {
                                        tls_span.in_scope(|| tracing::info!("connecting"));

                                        match start_handshake
                                            .into_stream(default_rustls_config)
                                            .await
                                        {
                                            Ok(as_stream) => {
                                                let stream = TokioIo::new(as_stream);

                                                let hyper_service = hyper::service::service_fn(
                                                    move |request: Request<Incoming>| {
                                                        let mut tower_service =
                                                            Extension(ConnectInfo(addr))
                                                                .layer(tower_service.clone());
                                                        tower_service.call(request)
                                                    },
                                                );

                                                match hyper_util::server::conn::auto::Builder::new(
                                                    TokioExecutor::new(),
                                                )
                                                .serve_connection_with_upgrades(
                                                    stream,
                                                    hyper_service,
                                                )
                                                .await
                                                {
                                                    Ok(()) => {
                                                        tls_span.in_scope(|| {
                                                            tracing::info!("shutdown");
                                                        });
                                                    }
                                                    Err(err) => tls_span.in_scope(
                                                        || tracing::warn!(%err, "disconnected"),
                                                    ),
                                                }
                                            }
                                            Err(err) => {
                                                tls_span
                                                    .in_scope(|| tracing::warn!(%err, "handshake"));
                                            }
                                        }
                                    }
                                } else {
                                    let apps = apps.read();

                                    if let Some(app) = apps.get(sni) {
                                        if let Err(err) = app.stream_tx.send((
                                            start_handshake,
                                            addr,
                                            tls_span.clone(),
                                        )) {
                                            tls_span.in_scope(|| tracing::error!(%err, "handoff"));
                                        }
                                    } else {
                                        tls_span.in_scope(|| tracing::warn!("no match"));
                                    }
                                }
                            } else {
                                let tls_span = span.in_scope(|| { if log_ips {
                                    tracing::info_span!("tls", ip = %addr.ip(), port = addr.port())
                                } else {
                                    tracing::info_span!("tls")
                                }});

                                tls_span.in_scope(|| tracing::warn!("no sni"));
                            }
                        });
                    }
                }
            },
        }

        Ok(())
    }
}
