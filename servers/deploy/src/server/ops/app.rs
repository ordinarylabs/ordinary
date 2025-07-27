use cbwaw::Auth;
use configinator::AppConfig;
use notatype::ContentObject;
use serde::Deserialize;
use skyhook::{App, SecurityMode};
use stewball::saferlmdb::{self, EnvBuilder};
use stewball::Storage;
use tokio::net::TcpListener;

use base64::{Engine, engine::general_purpose::STANDARD as b64};

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;

use std::fs::File;
use std::io::Write;
use std::process::Command;
use std::sync::Arc;

fn start_app(
    secure: bool,
    config: AppConfig,
    auth: Arc<Auth>,
    storage: Arc<Storage>,
) -> Result<(u16, Arc<App>, tokio::sync::broadcast::Sender<()>), &'static str> {
    let cert_dir_path = std::path::Path::new("./.ordinary").join(&config.domain.clone()).join("certs");

    match App::new(config, auth, storage) {
        Ok(app) => {
            let app = Arc::new(app);
    
            let app_clone = app.clone();
    
            let (tx, rx) = oneshot::channel();
            let (kill_tx, mut kill_rx) = tokio::sync::broadcast::channel::<()>(1);

    
            std::thread::spawn(move || {
                let domain = app_clone.config.domain.clone();
    
                if let Ok(rt) = tokio::runtime::Runtime::new() {
                    match rt.block_on(async move {
                        if let Ok(listener) = TcpListener::bind(format!("0.0.0.0:0")).await {
                            tracing::info!(
                                "{} running at: {}",
                                app_clone.config.domain,
                                listener.local_addr().unwrap()
                            );
    
                            if let Err(err) = tx.send(listener.local_addr().unwrap().port()) {
                                tracing::error!("{err}")
                            }

                            let mode = if secure {
                              SecurityMode::Secure(cert_dir_path.join("key.pem"),
                              cert_dir_path.join("crt.pem"))  
                            } else {
                                SecurityMode::Insecure
                            };
    
                            tokio::select! {
                                v = app_clone.start(
                                    listener,
                                    mode,
                                ) => v,
                                _ = kill_rx.recv() => Err(format!("{} killed", app_clone.config.domain).into())
                            }
                        } else {
                            Err(format!(
                                "failed to assign port for domain {}",
                                app_clone.config.domain
                            )
                            .into())
                        }
                    }) {
                        Ok(()) => tracing::info!("{} stopped.", domain),
                        Err(err) => tracing::error!("{err}")
                    }
                }
            });
    
            if let Ok(port) = rx.recv() {
                return Ok((port, app, kill_tx));
            }
        },
        Err(err) => {
            tracing::error!("failed to create app: {err}");
        }
    }

    Err("failed at some point".into())

}

#[axum::debug_handler]
pub async fn deploy(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    body: String,
) -> impl IntoResponse {
    // todo: validate claims
    if let Some(access_token) = headers.get("authorization") {
        if let Ok(access_token) = b64.decode(access_token) {
            if let Err(err) = state.auth.verify_access_token(&access_token) {
                tracing::error!("{err}");
                return (StatusCode::UNAUTHORIZED, Bytes::new());
            }
        }
    }

    let config: AppConfig = serde_json::from_str(&body).unwrap();
    let domain = config.domain.clone();

    let mut apps = state.apps.lock();

    if let Some((port, _, _)) = apps.get(&domain) {
        return (
            StatusCode::CONFLICT,
            Bytes::copy_from_slice(&port.to_be_bytes()),
        );
    }

    let store_path = format!("./.ordinary/{}", config.domain);
    std::fs::create_dir_all(&store_path).expect("couldn't create dir for LMDB");

    let env = Arc::new(unsafe {
        let mut env_builder = EnvBuilder::new().unwrap();
        env_builder.set_maxreaders(126).unwrap();
        env_builder.set_mapsize(16384 * 2560).unwrap();
        env_builder.set_maxdbs(10).unwrap();
        env_builder
            .open(&store_path, saferlmdb::open::Flags::empty(), 0o600)
            .unwrap()
    });

    // todo: use real encryption key
    let encryption_key = [0u8; 32];

    let auth = Arc::new(Auth::new(
        config.domain.clone(),
        config.auth.clone(),
        encryption_key,
        env.clone(),
    ).expect("failed to create auth"));

    let auth_clone = auth.clone();

    let storage = Arc::new(stewball::Storage::new(
        if let Some(models) = &config.models {
            models.clone()
        } else {
            vec![]
        },
        if let Some(content) = &config.content {
            content.definitions.clone()
        } else {
            vec![]
        },
        [0u8; 32], // todo: replace with a kdf from the encryption key above
        env.clone(),
    ).expect("failed to create storage"));

    let storage_clone = storage.clone();

    let mut dbs = state.dbs.lock();
    dbs.insert(domain.clone(), (env, auth, storage));

    if state.secure {
        let cert_dir_path = std::path::Path::new("./.ordinary").join(&config.domain).join("certs");
    
        std::fs::create_dir_all(&cert_dir_path).unwrap();
        let curr_dir = std::env::current_dir().unwrap();
        std::env::set_current_dir(&cert_dir_path).unwrap();
    
        // todo: check for existing cert and only generate new if expired
        // ?? will need to have real cert management likely using https://crates.io/crates/instant-acme
        let mut config_file = File::create("config").unwrap();
        config_file.write_all(
            b"[dn]
    CN=localhost
    [req]
    distinguished_name = dn
    [EXT]
    subjectAltName=DNS:localhost
    keyUsage=digitalSignature
    extendedKeyUsage=serverAuth",
        ).unwrap();
    
        let output = Command::new("openssl")
            .args([
                "req",
                "-x509",
                "-out",
                "crt.pem",
                "-keyout",
                "key.pem",
                "-newkey",
                "rsa:2048",
                "-nodes",
                "-sha256",
                "-subj",
                "/CN=localhost",
                "-extensions",
                "EXT",
                "-config",
                "./config",
            ])
            .output().unwrap();
    
        if !output.status.success() {
            tracing::error!(
                "failed to generate openssl certs for preview on localhost: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        } else {
            tracing::info!("open ssl certs successfully generated!")
        }
    
        std::env::set_current_dir(curr_dir).unwrap();
    }


    match start_app(state.secure, config, auth_clone, storage_clone) {
        Ok((port, app, kill_tx)) => {
            apps.insert(domain, (port, app, kill_tx));

            return (StatusCode::OK, Bytes::copy_from_slice(&port.to_be_bytes()));
        }
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new()),
    }
}

#[axum::debug_handler]
pub async fn patch(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    body: String,
) -> impl IntoResponse {
    // todo: validate claims
    if let Some(access_token) = headers.get("authorization") {
        if let Ok(access_token) = b64.decode(access_token) {
            if let Err(err) = state.auth.verify_access_token(&access_token) {
                tracing::error!("{err}");
                return (StatusCode::UNAUTHORIZED, Bytes::new());
            }
        }
    }

    let config: AppConfig = serde_json::from_str(&body).unwrap();
    let domain = config.domain.clone();

    let mut apps = state.apps.lock();
    let dbs = state.dbs.lock();

    if let Some((_env, auth, storage)) = dbs.get(&domain) {
        match start_app(state.secure, config, auth.clone(), storage.clone()) {
            Ok((port, app, kill_tx)) => {
                apps.insert(domain, (port, app, kill_tx));

                return (StatusCode::OK, Bytes::copy_from_slice(&port.to_be_bytes()));
            },
            Err(err) => tracing::error!("{err}"),
        }
    }

    if let Some((_port, app, kill_tx)) = apps.get(&domain) {
        if let Err(_) = kill_tx.send(()) {
            tracing::error!("failed to kill old {}", app.config.domain);
        } else {
            tracing::info!("old {} has been shut down.", app.config.domain);

        }
    }

    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[derive(Deserialize)]
struct MigrateBody {
    config: AppConfig,
    _content: Vec<ContentObject>,
}

#[axum::debug_handler]
pub async fn migrate(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    body: String,
) -> impl IntoResponse {
    if let Some(access_token) = headers.get("authorization") {
        if let Ok(access_token) = b64.decode(access_token) {
            if let Err(err) = state.auth.verify_access_token(&access_token) {
                tracing::error!("{err}");
                return (StatusCode::UNAUTHORIZED, Bytes::new());
            }
        }
    }

    let MigrateBody { config, _content }: MigrateBody = serde_json::from_str(&body).unwrap();
    let domain = config.domain.clone();

    let apps = state.apps.lock();

    if let Some((_port, _app, _)) = apps.get(&domain) {
        // todo: update the app config
        // todo: and rip over all the models and content to reformat them
    }

    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn list(
    State(_state): State<Arc<crate::server::ServerState>>,
    _body: Bytes,
) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn bridge(
    State(_state): State<Arc<crate::server::ServerState>>,
    _body: Bytes,
) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn kill(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    Path(domain): Path<String>,
) -> impl IntoResponse {
    if let Some(access_token) = headers.get("authorization") {
        if let Ok(access_token) = b64.decode(access_token) {
            if let Err(err) = state.auth.verify_access_token(&access_token) {
                tracing::error!("{err}");
                return (StatusCode::UNAUTHORIZED, Bytes::new());
            }
        }
    }

    let apps = state.apps.lock();

    if let Some((_, app, kill_tx)) = apps.get(&domain) {
        if let Err(_) = kill_tx.send(()) {
            tracing::error!("failed to kill {}", app.config.domain);
        } else {
            tracing::info!("{} has been shut down", app.config.domain);
        }
    }

    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn erase(
    State(_state): State<Arc<crate::server::ServerState>>,
    _body: Bytes,
) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}
