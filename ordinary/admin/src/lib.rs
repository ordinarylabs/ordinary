use insightful::Monitor;
use serde::Deserialize;
use skyhook::{App, AppConfig};
use stewball::cbwaw::{Auth, AuthConfig, DefaultCipherSuite, OsRng, ServerSetup};
use stewball::saferlmdb::{self, EnvBuilder};
use tokio::net::TcpListener;

use axum::Router;
use axum::response::Html;
use axum::routing::{get, put};

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use tokio::task::JoinHandle;

use std::collections::BTreeMap;
use std::sync::Arc;

use parking_lot::Mutex;

mod ops;

const INDEX_HTML: &'static str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/public/index.html"));
const CLIENT_JS: &'static str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/public/pkg/client.js"));
const CLIENT_BG_WASM: &'static [u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/public/pkg/client_bg.wasm"
));

pub struct Admin {
    config: AdminConfig,
}

#[derive(Deserialize)]
pub struct AdminConfig {}

struct AdminState {
    auth: Arc<Auth>,
    monitor: Arc<Monitor>,
    apps: Arc<Mutex<BTreeMap<String, (JoinHandle<()>, Arc<App>)>>>,
}

impl Admin {
    pub fn new(config: AdminConfig) -> Result<Admin, Box<dyn std::error::Error>> {
        Ok(Admin { config })
    }

    pub async fn start(&self) -> Result<(), Box<dyn std::error::Error>> {
        let mut rng = OsRng;
        let opaque = ServerSetup::<DefaultCipherSuite>::new(&mut rng);

        std::fs::create_dir_all("./admin")?;

        let env = Arc::new(unsafe {
            let mut env_builder = EnvBuilder::new().unwrap();
            env_builder.set_maxreaders(126).unwrap();
            env_builder.set_mapsize(10485760).unwrap();
            env_builder.set_maxdbs(6).unwrap();
            env_builder
                .open("./admin", saferlmdb::open::Flags::empty(), 0o600)
                .unwrap()
        });

        let auth = Arc::new(Auth::new(
            env.clone(),
            opaque,
            AuthConfig {
                name: "admin".into(),
                storage_key: [0u8; 32], // TODO: replace
                token_hmac_key: b"TODO: replace",
            },
        )?);

        let state = Arc::new(AdminState {
            auth,
            monitor: Arc::new(Monitor {}),
            apps: Arc::new(Mutex::new(BTreeMap::new())),
        });

        // ?? infrastructure changes all have to be run
        // ?? through the admin routes, and not the app
        // ?? servers themselves.
        let service = Router::new()
            // web portal
            .route("/", get(|| async { Html(INDEX_HTML) }))
            .route(
                "/pkg/client.js",
                get(|| async {
                    (
                        StatusCode::OK,
                        [("content-type", "text/javascript")],
                        CLIENT_JS,
                    )
                }),
            )
            .route(
                "/pkg/client_bg.wasm",
                get(|| async {
                    (
                        StatusCode::OK,
                        [("content-type", "application/wasm")],
                        CLIENT_BG_WASM,
                    )
                }),
            )
            // auth
            .route("/registration_start", put(ops::registration_start))
            .route("/registration_finish", put(ops::registration_finish))
            .route("/login_start", put(ops::login_start))
            .route("/login_finish", put(ops::login_finish))
            .route("/access_get", put(ops::access_get))
            .route("/group_create", put(ops::group_create))
            .route("/group_assign", put(ops::group_assign))
            // admin operations
            .route("/deploy", put(deploy))
            .route("/bridge", put(bridge))
            .route("/kill", put(kill))
            .route("/install", put(install))
            .route("/upload", put(upload))
            .route("/erase", put(erase))
            .with_state(state);

        println!("listening on 0.0.0.0:8080");
        let listener = TcpListener::bind("0.0.0.0:8080").await.unwrap();
        axum::serve(listener, service).await?;

        Ok(())
    }
}

#[axum::debug_handler]
async fn deploy(State(state): State<Arc<crate::AdminState>>, body: String) -> impl IntoResponse {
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

    // todo: apps should be configured to run on as a separate async task,
    // todo: on a separate thread, or as a separate process

    // ?? set up a storage sync socket, for connection to other nodes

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
async fn bridge(State(state): State<Arc<crate::AdminState>>, body: Bytes) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
async fn kill(State(state): State<Arc<crate::AdminState>>, body: Bytes) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
async fn install(State(state): State<Arc<crate::AdminState>>, body: Bytes) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
async fn upload(State(state): State<Arc<crate::AdminState>>, body: Bytes) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
async fn erase(State(state): State<Arc<crate::AdminState>>, body: Bytes) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

pub struct AdminClient {}

impl AdminClient {
    pub fn deploy_req() {}

    pub fn kill_req() {}

    pub fn install_req() {}

    pub fn upload_req() {}

    pub fn erase_req() {}
}
