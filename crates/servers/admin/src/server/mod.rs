mod ops;

use axum::body::Bytes;
use axum::http::HeaderValue;
use axum::http::Request;
use axum::{Extension, extract::ConnectInfo};
use hyper::HeaderMap;
use hyper::body::Incoming;
use hyper_util::rt::{TokioExecutor, TokioIo};
use skyhook::App;
use stewball::Storage;
use stewball::saferlmdb::{self, EnvBuilder, Environment};
use tokio::net::TcpListener;
use tower::Layer;

use axum::Router;
use axum::http::HeaderName;
use axum::response::Response;
use axum::routing::{get, put};

use axum::http::StatusCode;
use tower_http::classify::ServerErrorsFailureClass;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use uuid::Uuid;

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;

use tower::{Service, ServiceBuilder};
use tower_http::compression::CompressionLayer;
use tower_http::decompression::RequestDecompressionLayer;
use tower_http::trace::TraceLayer;
use tracing::Span;

use tokio_rustls::{
    TlsAcceptor,
    rustls::ServerConfig,
    rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
};

use cbwaw::{Auth, AuthClient};
use serde::{Deserialize, Serialize};

use std::fs;

use std::error::Error;

use base64::{Engine as B64Engine, engine::general_purpose::STANDARD as b64};

pub fn check_ordinary_auth(
    state: &crate::server::ServerState,
    headers: &HeaderMap,
) -> Result<Bytes, StatusCode> {
    if let Some(auth_header) = headers.get("authorization") {
        if let Ok(str_val) = auth_header.to_str() {
            if let Some(b64_token) = str_val.strip_prefix("Ordinary ") {
                if let Ok(access_token) = b64.decode(b64_token) {
                    match state.auth.verify_access_token(&access_token) {
                        Ok(claims) => return Ok(Bytes::copy_from_slice(claims)),
                        Err(err) => tracing::error!("{err}"),
                    }
                }
            }
        }
    }

    Err(StatusCode::UNAUTHORIZED)
}

const REQUEST_ID_HEADER: &'static str = "request-id";
const REDACTED: &'static str = "REDACTED";

fn rustls_server_config(
    key: impl AsRef<Path>,
    cert: impl AsRef<Path>,
) -> Result<Arc<ServerConfig>, Box<dyn Error>> {
    let key = PrivateKeyDer::from_pem_file(key).unwrap();

    let certs = CertificateDer::pem_file_iter(cert)?
        .map(|cert| cert.unwrap())
        .collect();

    let mut config = ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)?;

    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];

    Ok(Arc::new(config))
}

pub struct ServerState {
    pub secure: bool,
    pub secure_cookies: bool,
    pub log_headers: bool,
    pub log_ips: bool,
    pub log_size: bool,
    pub auth: Arc<Auth>,
    pub apps: Arc<Mutex<BTreeMap<String, (u16, Arc<App>, tokio::sync::broadcast::Sender<()>)>>>,
    pub dbs: Arc<Mutex<BTreeMap<String, (Arc<Environment>, Arc<Auth>, Arc<Storage>)>>>,
    pub env_name: String,
}

pub enum SecurityMode<P: AsRef<Path>> {
    Insecure,
    Secure(P, P),
}

pub struct AdminServer {
    auth: Arc<Auth>,
    _env: Arc<Environment>,
    config: DeploymentEnvConfig,
}

#[cfg(feature = "server")]
#[derive(Deserialize, Serialize)]
pub struct DeploymentEnvConfig {
    env_name: String,
    port: String,
}

#[cfg(feature = "server")]
impl AdminServer {
    pub fn init(
        env_name: &str,
        port: &str,
        password: &str,
    ) -> Result<(String, Vec<u8>), Box<dyn std::error::Error>> {
        let config = DeploymentEnvConfig {
            env_name: env_name.to_string(),
            port: port.to_string(),
        };
        let config_file = serde_json::to_string(&config)?;

        // todo: pass in the root for all these directories
        let str_path = format!("./.ordinary/environments/{}/data", env_name);
        let path = Path::new(&str_path);

        if path.exists() {
            return Err("environment already initialized".into());
        }

        fs::create_dir_all(path)?;
        fs::write(
            format!("./.ordinary/environments/{}/config.json", env_name),
            config_file,
        )?;

        let admin = AdminServer::new(&env_name)?;

        let (state, reg_start_req) =
            AuthClient::registration_start_req(b"root", password.as_bytes())?;
        let reg_start_res = admin.auth.registration_start(reg_start_req)?;

        let (private_key, reg_finish_req) = AuthClient::registration_finish_req(
            b"root",
            password.as_bytes(),
            &state,
            &reg_start_res,
        )?;
        let (reg_finish_res, _) = admin.auth.registration_finish(reg_finish_req)?;

        let totp = AuthClient::decrypt_totp_mfa(
            reg_finish_res,
            private_key,
            env_name.to_string(),
            "root".into(),
        )?;

        Ok((totp.get_url(), totp.secret))
    }

    pub fn new(env_name: &str) -> Result<AdminServer, Box<dyn std::error::Error>> {
        let config: DeploymentEnvConfig = serde_json::from_str(&fs::read_to_string(format!(
            "./.ordinary/environments/{}/config.json",
            env_name
        ))?)?;

        let mapsize: usize = 16384 * 64 * 100;
        tracing::info!(mapsize = %bytesize::ByteSize(mapsize as u64));

        let env = Arc::new(unsafe {
            let mut env_builder = EnvBuilder::new().unwrap();
            env_builder.set_maxreaders(126).unwrap();
            env_builder.set_mapsize(mapsize).unwrap();
            env_builder.set_maxdbs(10).unwrap();
            env_builder
                .open(
                    &format!("./.ordinary/environments/{}/data", config.env_name),
                    saferlmdb::open::Flags::empty(),
                    0o600,
                )
                .unwrap()
        });

        let auth = Arc::new(Auth::new(
            "admin".into(),
            None,
            [0u8; 32], // TODO: replace
            env.clone(),
        )?);

        Ok(AdminServer {
            config,
            auth,
            _env: env,
        })
    }

    pub async fn start<P>(
        &self,
        mode: SecurityMode<P>,
        secure_cookies: bool,
        log_headers: bool,
        log_ips: bool,
        log_size: bool,
    ) -> Result<(), Box<dyn std::error::Error>>
    where
        P: AsRef<Path>,
    {
        let state = Arc::new(ServerState {
            secure: if let SecurityMode::Insecure = mode {
                false
            } else {
                true
            },
            secure_cookies,
            log_headers,
            log_ips,
            log_size,
            auth: self.auth.clone(),
            apps: Arc::new(Mutex::new(BTreeMap::new())),
            dbs: Arc::new(Mutex::new(BTreeMap::new())),
            env_name: self.config.env_name.clone(),
        });

        let port = self.config.port.clone();

        let request_id = HeaderName::from_static(REQUEST_ID_HEADER);

        let env_name_arc = Arc::new(state.env_name.clone());
        let env_name = state.env_name.clone();

        let service = Router::new()
            // auth ops
            .route("/login_start", put(ops::auth::login_start))
            .route("/login_finish", put(ops::auth::login_finish))
            .route("/logout", put(ops::auth::logout))
            .route("/access_get", put(ops::auth::access_get))
            // user ops
            .route("/user_list", put(ops::user::list))
            .route("/user_create", put(ops::user::create))
            .route("/user_delete", put(ops::user::delete))
            // app ops
            .route("/app_deploy", put(ops::app::deploy))
            .route("/app_patch", put(ops::app::patch))
            .route("/app_migrate", put(ops::app::migrate))
            .route("/app_list", put(ops::app::list))
            .route("/app_bridge", put(ops::app::bridge))
            .route("/app_kill/{domain}", put(ops::app::kill))
            .route("/app_erase/{domain}", put(ops::app::erase))
            .route("/app_accounts_list/{domain}", get(ops::app::accounts_list))
            .route("/app_items_list/{domain}/{idx}", get(ops::app::items_list))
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
            .route("/logs/{domain}/{from}/{to}", get(ops::logs::get))
            .fallback(|| async { (StatusCode::NOT_FOUND, "404 not found") })
            .with_state(state)
            .layer(
                ServiceBuilder::new()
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

                                match request_id {
                                    Some(rid) => {
                                        tracing::info_span!(
                                            "admin",
                                            env = *env_name_arc,
                                            id = ?rid,
                                        )
                                    }
                                    None => {
                                        tracing::info_span!(
                                            "admin",
                                            env = *env_name_arc,
                                            id = Uuid::new_v4().to_string(),
                                        )
                                    }
                                }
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

                                let ip = log_ips.then(|| {
                                    req.extensions()
                                        .get::<ConnectInfo<SocketAddr>>()
                                        .map(|addr| tracing::field::debug(addr.ip()))
                                });

                                tracing::info!(
                                    ip,
                                    version = ?req.version(),
                                    method = %req.method(),
                                    uri = %req.uri(),
                                    headers,
                                    "req"
                                )
                            })
                            .on_response(move |res: &Response<_>, _: Duration, _: &Span| {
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

                                if status >= 500 {
                                    tracing::error!(status, headers, "res")
                                } else if status >= 400 {
                                    tracing::warn!(status, headers, "res")
                                } else {
                                    tracing::info!(status, headers, "res")
                                }
                            })
                            .on_failure(
                                |error: ServerErrorsFailureClass, _: Duration, _: &Span| {
                                    tracing::error!(
                                        error = %error,
                                        "fail"
                                    )
                                },
                            ),
                    )
                    .layer(PropagateRequestIdLayer::new(request_id)),
            );

        let listener = TcpListener::bind(format!("0.0.0.0:{port}")).await?;
        let local_addr = listener.local_addr()?;

        let span = tracing::info_span!("server", env = &env_name);
        span.in_scope(|| {
            tracing::info!("listening on {}", local_addr);
        });

        match mode {
            SecurityMode::Insecure => {
                axum::serve(
                    listener,
                    service.into_make_service_with_connect_info::<SocketAddr>(),
                )
                .await?;
            }
            SecurityMode::Secure(key_path, cert_path) => {
                let rustls_config = rustls_server_config(key_path, cert_path)?;
                let tls_acceptor = TlsAcceptor::from(rustls_config);

                loop {
                    let tower_service = service.clone();
                    let tls_acceptor = tls_acceptor.clone();

                    let (cnx, ip) = listener.accept().await?;

                    let span = span.clone();

                    tokio::spawn(async move {
                        let Ok(stream) = tls_acceptor.accept(cnx).await else {
                            span.in_scope(|| {
                                tracing::error!(ip = ?ip, "tls handshake");
                            });

                            return;
                        };

                        let stream = TokioIo::new(stream);

                        let hyper_service =
                            hyper::service::service_fn(move |request: Request<Incoming>| {
                                let mut tower_service =
                                    Extension(ConnectInfo(ip)).layer(tower_service.clone());
                                tower_service.call(request)
                            });

                        let ret =
                            hyper_util::server::conn::auto::Builder::new(TokioExecutor::new())
                                .serve_connection_with_upgrades(stream, hyper_service)
                                .await;

                        if let Err(err) = ret {
                            span.in_scope(|| {
                                tracing::error!(ip = ?ip, "{err}");
                            });
                        }
                    });
                }
            }
        }

        Ok(())
    }
}
