use configinator::AppConfig;
use skyhook::App;
use tokio::net::TcpListener;

use base64::{Engine, engine::general_purpose::STANDARD as b64};

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;

use std::sync::Arc;

#[axum::debug_handler]
pub async fn deploy(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    body: String,
) -> impl IntoResponse {
    if let Some(access_token) = headers.get("authorization") {
        if let Ok(access_token) = b64.decode(access_token) {
            println!("{:?}", access_token);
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

    // todo: use real encryption key
    if let Ok(app) = App::new(config, [0u8; 32]) {
        let app = Arc::new(app);

        let app_clone = app.clone();

        let (tx, rx) = oneshot::channel();

        let handle = std::thread::spawn(|| {
            if let Ok(rt) = tokio::runtime::Runtime::new() {
                rt.block_on(async move {
                    if let Ok(listener) = TcpListener::bind(format!("0.0.0.0:0")).await {
                        println!(
                            "{} running at: {}",
                            app_clone.config.domain,
                            listener.local_addr().unwrap()
                        );

                        if let Err(err) = tx.send(listener.local_addr().unwrap().port()) {
                            println!("{err}")
                        }

                        if let Err(err) = app_clone.start(listener).await {
                            println!("{err}");
                        }
                    }
                });
            }
        });

        if let Ok(port) = rx.recv() {
            apps.insert(domain, (port, handle, app));

            return (StatusCode::OK, Bytes::copy_from_slice(&port.to_be_bytes()));
        }

        drop(apps);
    }

    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn migrate(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    body: String,
) -> impl IntoResponse {
    if let Some(access_token) = headers.get("authorization") {
        if let Ok(access_token) = b64.decode(access_token) {
            println!("{:?}", access_token);
        }
    }

    let config: AppConfig = serde_json::from_str(&body).unwrap();
    let domain = config.domain.clone();

    let apps = state.apps.lock();

    if let Some((_port, _, _app)) = apps.get(&domain) {
        // todo: update the app config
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
    State(_state): State<Arc<crate::server::ServerState>>,
    _body: Bytes,
) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn erase(
    State(_state): State<Arc<crate::server::ServerState>>,
    _body: Bytes,
) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}
