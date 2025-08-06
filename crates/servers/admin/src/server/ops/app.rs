use cbwaw::Auth;
use configinator::AppConfig;
use notatype::ContentObject;
use serde::Deserialize;
use skyhook::{App, SecurityMode};
use stewball::Storage;
use stewball::saferlmdb::{self, EnvBuilder};
use tokio::net::TcpListener;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use tracing::instrument;

use std::sync::Arc;

#[axum::debug_handler]
pub async fn deploy(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    body: String,
) -> impl IntoResponse {
    let span = tracing::info_span!(
        "deploy",
        domain = tracing::field::Empty,
        version = tracing::field::Empty
    );

    span.in_scope(|| {
        tracing::info!("deploying");

        // todo: validate claims
        let _claims = match crate::server::check_ordinary_auth(&state, &headers) {
            Ok(claims) => claims,
            Err(code) => return (code, Bytes::new()),
        };

        let config: AppConfig = serde_json::from_str(&body).unwrap();
        let domain = config.domain.clone();

        span.record("domain", &domain);
        span.record("version", &config.version);

        let mut apps = state.apps.lock();

        if let Some((port, _, _)) = apps.get(&domain) {
            return (
                StatusCode::CONFLICT,
                Bytes::copy_from_slice(&port.to_be_bytes()),
            );
        }

        // todo: need to use a configured path here
        let store_path = format!("./.ordinary/{}", config.domain);
        std::fs::create_dir_all(&store_path).expect("couldn't create dir for LMDB");

        let mapsize: usize = 16384 * 64 * 100;
        tracing::info!(mapsize = %bytesize::ByteSize(mapsize as u64));

        let env = Arc::new(unsafe {
            let mut env_builder = EnvBuilder::new().unwrap();
            env_builder.set_maxreaders(126).unwrap();
            env_builder.set_mapsize(mapsize).unwrap();
            env_builder.set_maxdbs(10).unwrap();
            env_builder
                .open(&store_path, saferlmdb::open::Flags::empty(), 0o600)
                .unwrap()
        });

        // todo: use real encryption key
        let encryption_key = [0u8; 32];

        let auth = Arc::new(
            Auth::new(
                config.domain.clone(),
                config.auth.clone(),
                encryption_key,
                env.clone(),
            )
            .expect("failed to create auth"),
        );

        let auth_clone = auth.clone();

        let storage = Arc::new(
            stewball::Storage::new(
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
                std::path::Path::new(&store_path).join("search"),
                state.log_size,
            )
            .expect("failed to create storage"),
        );

        let storage_clone = storage.clone();

        let mut dbs = state.dbs.lock();
        dbs.insert(domain.clone(), (env, auth, storage));

        if state.secure {
            let cert_dir_path = std::path::Path::new("./.ordinary")
                .join(&config.domain)
                .join("certs");
            certifiably::generate_self_signed_localhost_certs(cert_dir_path).unwrap();
        }

        match start_app(
            state.secure,
            state.secure_cookies,
            state.log_headers,
            state.log_ips,
            config,
            auth_clone,
            storage_clone,
        ) {
            Ok((port, app, kill_tx)) => {
                tracing::info!(port, "deployed");

                apps.insert(domain, (port, app, kill_tx));

                return (StatusCode::OK, Bytes::copy_from_slice(&port.to_be_bytes()));
            }
            Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new()),
        }
    })
}

#[axum::debug_handler]
pub async fn patch(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    body: String,
) -> impl IntoResponse {
    let span = tracing::info_span!(
        "patch",
        domain = tracing::field::Empty,
        version = tracing::field::Empty
    );

    span.in_scope(|| {
        tracing::info!("patching");

        // todo: validate claims
        let _claims = match crate::server::check_ordinary_auth(&state, &headers) {
            Ok(claims) => claims,
            Err(code) => return (code, Bytes::new()),
        };

        let config: AppConfig = serde_json::from_str(&body).unwrap();
        let domain = config.domain.clone();

        span.record("domain", &domain);
        span.record("version", &config.version);

        let mut apps = state.apps.lock();
        let dbs = state.dbs.lock();

        if let Some((_env, auth, storage)) = dbs.get(&domain) {
            match start_app(
                state.secure,
                state.secure_cookies,
                state.log_headers,
                state.log_ips,
                config,
                auth.clone(),
                storage.clone(),
            ) {
                Ok((port, app, kill_tx)) => {
                    if let Some((port, app, kill_tx)) = apps.get(&domain) {
                        if let Err(err) = kill_tx.send(()) {
                            tracing::error!(%err, "kill failed");
                        } else {
                            tracing::info!(port, version = &app.config.version, "killed");
                        }
                    }

                    apps.insert(domain, (port, app, kill_tx));

                    return (StatusCode::OK, Bytes::copy_from_slice(&port.to_be_bytes()));
                }
                Err(err) => tracing::error!(%err, "start failed"),
            }
        }

        (StatusCode::OK, Bytes::new())
    })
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
    let span = tracing::info_span!(
        "migrate",
        domain = tracing::field::Empty,
        version = tracing::field::Empty
    );

    span.in_scope(|| {
        tracing::info!("migrating");

        // todo: verify user has perms to migrate apps
        let _claims = match crate::server::check_ordinary_auth(&state, &headers) {
            Ok(claims) => claims,
            Err(code) => return (code, Bytes::new()),
        };

        let MigrateBody { config, _content }: MigrateBody = serde_json::from_str(&body).unwrap();
        let domain = config.domain.clone();

        span.record("domain", &domain);
        span.record("version", &config.version);

        let apps = state.apps.lock();

        if let Some((_port, _app, _)) = apps.get(&domain) {
            // todo: update the app config
            // todo: and rip over all the models and content to reformat them
        }

        (StatusCode::OK, Bytes::new())
    })
}

#[axum::debug_handler]
pub async fn list(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    _body: Bytes,
) -> impl IntoResponse {
    // todo: verify user has perms to list apps
    let _claims = match crate::server::check_ordinary_auth(&state, &headers) {
        Ok(claims) => claims,
        Err(code) => return (code, Bytes::new()),
    };

    (StatusCode::OK, Bytes::new())
}

#[axum::debug_handler]
pub async fn bridge(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    _body: Bytes,
) -> impl IntoResponse {
    // todo: verify user has perms to bridge apps
    let _claims = match crate::server::check_ordinary_auth(&state, &headers) {
        Ok(claims) => claims,
        Err(code) => return (code, Bytes::new()),
    };

    (StatusCode::OK, Bytes::new())
}

#[axum::debug_handler]
pub async fn kill(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    Path(domain): Path<String>,
) -> impl IntoResponse {
    let span = tracing::info_span!("kill", domain);

    span.in_scope(|| {
        tracing::info!("killing");

        // todo: verify user has perms to kill app
        let _claims = match crate::server::check_ordinary_auth(&state, &headers) {
            Ok(claims) => claims,
            Err(code) => return (code, Bytes::new()),
        };

        let apps = state.apps.lock();

        if let Some((port, app, kill_tx)) = apps.get(&domain) {
            if let Err(err) = kill_tx.send(()) {
                tracing::error!(%err, "kill failed");
            } else {
                tracing::info!(port, version = &app.config.version, "killed");
            }
        }

        (StatusCode::OK, Bytes::new())
    })
}

#[axum::debug_handler]
pub async fn erase(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    Path(domain): Path<String>,
) -> impl IntoResponse {
    let span = tracing::info_span!("erase", domain);

    span.in_scope(|| {
        tracing::info!("erasing");

        // todo: verify user has perms to erase app
        let _claims = match crate::server::check_ordinary_auth(&state, &headers) {
            Ok(claims) => claims,
            Err(code) => return (code, Bytes::new()),
        };

        let apps = state.apps.lock();

        if let Some((port, app, kill_tx)) = apps.get(&domain) {
            if let Err(err) = kill_tx.send(()) {
                tracing::error!(%err, "kill failed");
            } else {
                tracing::info!(port, version = &app.config.version, "killed");
            }
        }

        // todo: erase

        (StatusCode::OK, Bytes::new())
    })
}

#[axum::debug_handler]
pub async fn accounts_list(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    Path(domain): Path<String>,
) -> impl IntoResponse {
    let span = tracing::info_span!("account_list", domain);

    span.in_scope(|| {
        tracing::info!("listing");

        // todo: verify user has perms to list the accounts in the app
        let _claims = match crate::server::check_ordinary_auth(&state, &headers) {
            Ok(claims) => claims,
            Err(code) => return (code, Bytes::new()),
        };

        let apps = state.apps.lock();

        if let Some((_, app, _)) = apps.get(&domain) {
            match app.list_accounts() {
                Ok(accounts) => return (StatusCode::OK, accounts),
                Err(err) => tracing::error!(%err, "failed to list accounts"),
            }
        }

        (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
    })
}

#[axum::debug_handler]
pub async fn items_list(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    Path((domain, idx)): Path<(String, u8)>,
) -> impl IntoResponse {
    let span = tracing::info_span!("items_list", domain, idx);

    span.in_scope(|| {
        tracing::info!("listing");

        // todo: verify user has perms to list the items in the app
        let _claims = match crate::server::check_ordinary_auth(&state, &headers) {
            Ok(claims) => claims,
            Err(code) => return (code, Bytes::new()),
        };

        let apps = state.apps.lock();

        if let Some((_, app, _)) = apps.get(&domain) {
            match app.list_items(idx, None) {
                Ok(items) => return (StatusCode::OK, items),
                Err(err) => tracing::error!(%err, "failed to list items"),
            }
        }

        (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
    })
}

#[instrument(skip(config, auth, storage))]
fn start_app(
    secure: bool,
    secure_cookies: bool,
    log_headers: bool,
    log_ips: bool,
    config: AppConfig,
    auth: Arc<Auth>,
    storage: Arc<Storage>,
) -> Result<(u16, Arc<App>, tokio::sync::broadcast::Sender<()>), &'static str> {
    let cert_dir_path = std::path::Path::new("./.ordinary")
        .join(&config.domain.clone())
        .join("certs");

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
                                    secure_cookies,
                                    log_headers,
                                    log_ips,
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
        }
        Err(err) => {
            tracing::error!("failed to create app: {err}");
        }
    }

    Err("failed at some point".into())
}
