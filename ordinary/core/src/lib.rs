use serde::Deserialize;
use skyhook::{App, AppConfig};
use tokio::net::TcpListener;

use axum::Router;
use axum::routing::put;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use tokio::task::JoinHandle;

use std::collections::BTreeMap;
use std::sync::Arc;

use parking_lot::Mutex;

pub struct Kernel {
    config: KernelConfig,
}

#[derive(Deserialize)]
pub struct KernelConfig {}

struct KernelState {
    apps: Arc<Mutex<BTreeMap<String, (JoinHandle<()>, Arc<App>)>>>,
}

impl Kernel {
    pub fn new(config: KernelConfig) -> Result<Kernel, Box<dyn std::error::Error>> {
        Ok(Kernel { config })
    }

    pub async fn start(&self) -> Result<(), Box<dyn std::error::Error>> {
        let state = Arc::new(KernelState {
            apps: Arc::new(Mutex::new(BTreeMap::new())),
        });

        // ?? infrastructure changes all have to be run
        // ?? through the kernel routes, and not the app
        // ?? servers themselves.
        let service = Router::new()
            .route("/deploy", put(deploy))
            .route("/bridge", put(bridge))
            .route("/kill", put(kill))
            .route("/install", put(install))
            .route("/upload", put(upload))
            .route("/erase", put(erase))
            .with_state(state);

        let listener = TcpListener::bind("0.0.0.0:8080").await.unwrap();
        axum::serve(listener, service).await?;

        Ok(())
    }
}

#[axum::debug_handler]
async fn deploy(State(state): State<Arc<crate::KernelState>>, body: String) -> impl IntoResponse {
    // !! config is used to define the shape/bounds of the application.
    // !! the plugins, templates and connections have to be inserted/established
    // !! using individual commands/requests.
    let config: AppConfig = toml::from_str(&body).unwrap();
    let name = config.name.clone();

    let app = Arc::new(App::new(config).expect("failed to create app"));

    let mut apps = state.apps.lock();

    if apps.contains_key(&name) {
        return (StatusCode::CONFLICT, Bytes::new());
    }

    let app_clone = app.clone();

    // start the app instance in a new task
    let handle = tokio::spawn(async move {
        let listener = TcpListener::bind(format!("0.0.0.0:0")).await.unwrap();

        println!(
            "{} running on port: {}",
            app_clone.config.name,
            listener.local_addr().unwrap()
        );

        app_clone
            .start("./", listener)
            .await
            .expect("failed to start app")
    });

    apps.insert(name, (handle, app));
    drop(apps);

    (StatusCode::OK, Bytes::new())
}

#[axum::debug_handler]
async fn bridge(State(state): State<Arc<crate::KernelState>>, body: Bytes) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
async fn kill(State(state): State<Arc<crate::KernelState>>, body: Bytes) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
async fn install(State(state): State<Arc<crate::KernelState>>, body: Bytes) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
async fn upload(State(state): State<Arc<crate::KernelState>>, body: Bytes) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
async fn erase(State(state): State<Arc<crate::KernelState>>, body: Bytes) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

pub struct KernelClient {}

impl KernelClient {
    pub fn deploy_req() {}

    pub fn kill_req() {}

    pub fn install_req() {}

    pub fn upload_req() {}

    pub fn erase_req() {}
}
