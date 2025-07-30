mod ops;

use axum::body::Bytes;
use axum::http::Request;
use cbwaw::Auth;
use hyper::HeaderMap;
use hyper::body::Incoming;
use hyper_util::rt::{TokioExecutor, TokioIo};
use skyhook::App;
use stewball::Storage;
use stewball::saferlmdb::Environment;
use tokio::net::TcpListener;

use axum::Router;
use axum::http::{HeaderName, HeaderValue, header};
use axum::response::{Html, Response};
use axum::routing::{get, put};

use axum::http::StatusCode;
use tower_http::classify::ServerErrorsFailureClass;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use uuid::Uuid;

use std::collections::BTreeMap;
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
                        Ok(claims) => Ok(Bytes::copy_from_slice(claims)),
                        Err(err) => {
                            tracing::error!("{err}");
                            return Err(StatusCode::UNAUTHORIZED);
                        }
                    }
                } else {
                    return Err(StatusCode::UNAUTHORIZED);
                }
            } else {
                return Err(StatusCode::UNAUTHORIZED);
            }
        } else {
            return Err(StatusCode::UNAUTHORIZED);
        }
    } else {
        return Err(StatusCode::UNAUTHORIZED);
    }
}

const INDEX_HTML: &'static str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/public/index.html"));
const CLIENT_JS: &'static str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/public/pkg/client.js"));
const CLIENT_BG_WASM: &'static [u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/public/pkg/client_bg.wasm"
));
const PUBLIC_ASSETS_LOGO_PNG: &'static [u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/public/assets/logo.png"
));

const REQUEST_ID_HEADER: &'static str = "request-id";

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
    pub auth: Arc<Auth>,
    pub apps: Arc<Mutex<BTreeMap<String, (u16, Arc<App>, tokio::sync::broadcast::Sender<()>)>>>,
    pub dbs: Arc<Mutex<BTreeMap<String, (Arc<Environment>, Arc<Auth>, Arc<Storage>)>>>,
    pub env_name: String,
}

pub enum SecurityMode<P: AsRef<Path>> {
    Insecure,
    Secure(P, P),
}

pub async fn server<P>(
    state: Arc<ServerState>,
    port: String,
    mode: SecurityMode<P>,
) -> Result<(), Box<dyn Error>>
where
    P: AsRef<Path>,
{
    let request_id = HeaderName::from_static(REQUEST_ID_HEADER);

    let env_name = Arc::new(state.env_name.clone());

    let service = Router::new()
        // console
        .route("/", get(|| async { Html(INDEX_HTML) }))
        .route(
            "/pkg/client.js",
            get(|| async {
                (
                    StatusCode::OK,
                    [(
                        header::CONTENT_TYPE,
                        HeaderValue::from_static(mime::TEXT_JAVASCRIPT.as_ref()),
                    )],
                    CLIENT_JS,
                )
            }),
        )
        .route(
            "/pkg/client_bg.wasm",
            get(|| async {
                (
                    StatusCode::OK,
                    [(header::CONTENT_TYPE, "application/wasm")],
                    CLIENT_BG_WASM,
                )
            }),
        )
        .route(
            "/assets/logo.png",
            get(|| async {
                (
                    StatusCode::OK,
                    [(
                        header::CONTENT_TYPE,
                        HeaderValue::from_static(mime::IMAGE_PNG.as_ref()),
                    )],
                    PUBLIC_ASSETS_LOGO_PNG,
                )
            }),
        )
        // auth ops
        .route("/login_start", put(ops::auth::login_start))
        .route("/login_finish", put(ops::auth::login_finish))
        .route("/logout", put(ops::auth::logout))
        .route("/access_get", put(ops::auth::access_get))
        // user ops
        .route("/user_list", put(ops::user::list))
        .route("/user_create", put(ops::user::create))
        .route("/user_add", put(ops::user::add))
        .route("/user_assign", put(ops::user::assign))
        .route("/user_remove", put(ops::user::remove))
        .route("/user_settings_get", put(ops::user::get_settings))
        .route("/user_settings_put", put(ops::user::put_settings))
        // env config ops
        .route("/config_get", put(ops::config::get))
        .route("/config_put", put(ops::config::put))
        // app ops
        .route("/app_deploy", put(ops::app::deploy))
        .route("/app_patch", put(ops::app::patch))
        .route("/app_migrate", put(ops::app::migrate))
        .route("/app_list", put(ops::app::list))
        .route("/app_bridge", put(ops::app::bridge))
        .route("/app_kill/{domain}", put(ops::app::kill))
        .route("/app_erase/{domain}", put(ops::app::erase))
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
                                        "req",
                                        env = *env_name,
                                        method = %req.method(),
                                        uri = %req.uri(),
                                        version = ?req.version(),
                                        id = ?rid
                                    )
                                }
                                None => {
                                    tracing::info_span!(
                                        "req",
                                        env = *env_name,
                                        method = %req.method(),
                                        uri = %req.uri(),
                                        version = ?req.version(),
                                        id = Uuid::new_v4().to_string()
                                    )
                                }
                            }
                        })
                        .on_request(|req: &Request<_>, _: &Span| {
                            tracing::info!(
                                headers = ?req.headers(),
                                "request"
                            )
                        })
                        .on_response(|res: &Response<_>, latency: Duration, _: &Span| {
                            tracing::info!(
                                status = res.status().as_u16(),
                                latency = latency.as_micros() as u64,
                                headers = ?res.headers(),
                                "response"
                            )
                        })
                        .on_failure(
                            |error: ServerErrorsFailureClass, latency: Duration, _: &Span| {
                                tracing::error!(
                                    error = %error,
                                    latency = latency.as_micros() as u64,
                                    "failure"
                                )
                            },
                        ),
                )
                .layer(PropagateRequestIdLayer::new(request_id)),
        );

    let listener = TcpListener::bind(format!("0.0.0.0:{port}")).await?;
    tracing::debug!("admin listening on {}", listener.local_addr()?);

    match mode {
        SecurityMode::Insecure => {
            axum::serve(listener, service).await?;
            Ok(())
        }
        SecurityMode::Secure(key_path, cert_path) => {
            let rustls_config = rustls_server_config(key_path, cert_path)?;
            let tls_acceptor = TlsAcceptor::from(rustls_config);

            loop {
                let tower_service = service.clone();
                let tls_acceptor = tls_acceptor.clone();

                let (cnx, addr) = listener.accept().await?;

                tokio::spawn(async move {
                    let Ok(stream) = tls_acceptor.accept(cnx).await else {
                        tracing::error!("error during tls handshake connection from {}", addr);
                        return;
                    };

                    let stream = TokioIo::new(stream);

                    let hyper_service =
                        hyper::service::service_fn(move |request: Request<Incoming>| {
                            tower_service.clone().call(request)
                        });

                    let ret = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new())
                        .serve_connection_with_upgrades(stream, hyper_service)
                        .await;

                    if let Err(err) = ret {
                        tracing::warn!("error serving connection from {}: {}", addr, err);
                    }
                });
            }
        }
    }
}
