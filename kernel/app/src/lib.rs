mod ops;

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::Router;
use axum::routing::put;

use tokio::net::TcpListener;
use tower_http::services::ServeDir;

use insightful::Monitor;
use serde::Deserialize;
use startmeup::Plugin;
use stencilr::Template;
use stewball::{Storage, cbwaw::Auth};

use stewball::{
    cbwaw::{DefaultCipherSuite, OsRng, ServerSetup},
    saferlmdb::{self, EnvBuilder},
};

pub struct App {
    pub config: AppConfig,
    state: Arc<AppState>,
}

#[derive(Deserialize)]
pub struct AppConfig {}

struct AppState {
    auth: Arc<Auth>,
    monitor: Arc<Monitor>,
    storage: Arc<Storage>,
    plugins: BTreeMap<String, Plugin>,
    templates: BTreeMap<String, Template>,
}

impl App {
    pub fn new(config: Option<String>) -> Result<App, Box<dyn std::error::Error>> {
        let config: AppConfig = match config {
            Some(c) => toml::from_str(&c)?,
            // default
            None => AppConfig {},
        };

        let mut rng = OsRng;
        let opaque = ServerSetup::<DefaultCipherSuite>::new(&mut rng);

        std::fs::create_dir_all("./store")?;

        let env = Arc::new(unsafe {
            let mut env_builder = EnvBuilder::new().unwrap();
            env_builder.set_maxreaders(126).unwrap();
            env_builder.set_mapsize(10485760).unwrap();
            env_builder.set_maxdbs(6).unwrap();
            env_builder
                .open("./store", saferlmdb::open::Flags::empty(), 0o600)
                .unwrap()
        });

        let auth = Arc::new(Auth::new(env.clone(), opaque, b"TODO: replace")?);
        let storage = Arc::new(stewball::Storage::new(env, auth.clone())?);

        Ok(App {
            config,
            state: Arc::new(AppState {
                auth,
                monitor: Arc::new(Monitor {}),
                storage,
                plugins: BTreeMap::new(),
                templates: BTreeMap::new(),
            }),
        })
    }

    pub async fn start(
        &self,
        assets_dir: &str,
        listener: TcpListener,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let service = Router::new()
            .fallback_service(ServeDir::new(assets_dir).append_index_html_on_directories(true))
            .route("/registration_start", put(ops::registration_start))
            .route("/registration_finish", put(ops::registration_finish))
            .route("/login_start", put(ops::login_start))
            .route("/login_finish", put(ops::login_finish))
            .route("/access_get", put(ops::access_get))
            .route("/group_create", put(ops::group_create))
            .route("/group_assign", put(ops::group_assign))
            .route("/storage_put", put(ops::storage_put))
            .route("/storage_query", put(ops::storage_query))
            .route("/storage_delete", put(ops::storage_delete))
            .route("/execute/{plugin}", put(ops::execute))
            .route("/process/{template}", put(ops::process))
            .with_state(self.state.clone());

        axum::serve(listener, service).await?;

        Ok(())
    }
}
