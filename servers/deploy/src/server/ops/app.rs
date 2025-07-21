use cbwaw::Auth;
use configinator::AppConfig;
use notatype::ContentObject;
use serde::Deserialize;
use skyhook::App;
use stewball::saferlmdb::{self, EnvBuilder};
use stewball::Storage;
use tokio::net::TcpListener;

use base64::{Engine, engine::general_purpose::STANDARD as b64};

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;

use std::sync::Arc;

fn start_app(
    config: AppConfig,
    auth: Arc<Auth>,
    storage: Arc<Storage>,
) -> Result<(u16, Arc<App>, tokio::sync::broadcast::Sender<()>), &'static str> {
    match App::new(config, auth, storage) {
        Ok(app) => {
            let app = Arc::new(app);
    
            let app_clone = app.clone();
    
            let (tx, rx) = oneshot::channel();
            let (kill_tx, mut kill_rx) = tokio::sync::broadcast::channel::<()>(1);
    
            std::thread::spawn(|| {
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
    
                            tokio::select! {
                                v = app_clone.start(listener) => v,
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
        env_builder.set_mapsize(10485760 * 2).unwrap();
        env_builder.set_maxdbs(10).unwrap();
        env_builder
            .open(&store_path, saferlmdb::open::Flags::empty(), 0o600)
            .unwrap()
    });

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

    // todo: use real encryption key
    match start_app(config, auth_clone, storage_clone) {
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

    // todo: attempt to reuse port
    if let Some((_port, app, kill_tx)) = apps.get(&domain) {
        if let Err(_) = kill_tx.send(()) {
            tracing::error!("failed to kill {}", app.config.domain);
        } else {
            tracing::info!("{} has been shut down. restarting...", app.config.domain);

            if let Some((_env, auth, storage)) = dbs.get(&domain) {
                match start_app(config, auth.clone(), storage.clone()) {
                    Ok((port, app, kill_tx)) => {
                        apps.insert(domain, (port, app, kill_tx));
    
                        return (StatusCode::OK, Bytes::copy_from_slice(&port.to_be_bytes()));
                    },
                    Err(err) => tracing::error!("{err}"),
                }
            }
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
