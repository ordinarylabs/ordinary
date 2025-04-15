mod ops;

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::Router;
use axum::routing::put;

use stewball::StorageConfig;
use stewball::cbwaw::AuthConfig;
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

use parking_lot::RwLock;

pub struct App {
    pub config: AppConfig,
    state: Arc<AppState>,
}

#[derive(Deserialize)]
pub struct AppConfig {
    pub name: String,
}

struct AppState {
    auth: Arc<Auth>,
    monitor: Arc<Monitor>,
    storage: Arc<Storage>,
    // ** plugins and templates probably need to be stored
    // ** in something persistent so that they can quickly
    // ** recover when rebooted.
    plugins: Arc<RwLock<BTreeMap<String, Plugin>>>,
    templates: Arc<RwLock<BTreeMap<String, Template>>>,
}

impl AppState {
    pub fn insert_plugin(&self, plugin: Plugin) {
        let mut plugins = self.plugins.write();
        plugins.insert(plugin.name.clone(), plugin);
    }

    pub fn insert_template(&self, template: Template) {
        let mut templates = self.templates.write();
        templates.insert(template.name.clone(), template);
    }
}

impl App {
    pub fn new(config: AppConfig) -> Result<App, Box<dyn std::error::Error>> {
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

        let auth = Arc::new(Auth::new(
            env.clone(),
            opaque,
            AuthConfig {
                name: config.name.clone(),
                storage_key: [0u8; 32], // TODO: replace
                token_hmac_key: b"TODO: replace",
            },
        )?);

        let storage = Arc::new(stewball::Storage::new(
            env,
            auth.clone(),
            [0u8; 32],
            StorageConfig {
                name: config.name.clone(),
            },
        )?);

        Ok(App {
            config,
            state: Arc::new(AppState {
                auth,
                monitor: Arc::new(Monitor {}),
                storage,
                plugins: Arc::new(RwLock::new(BTreeMap::new())),
                templates: Arc::new(RwLock::new(BTreeMap::new())),
            }),
        })
    }

    pub fn insert_plugin(&self, plugin: Plugin) {
        self.state.insert_plugin(plugin);
    }

    pub fn insert_template(&self, template: Template) {
        self.state.insert_template(template);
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
            // todo: should have a "/register_identity", "/get_identity_access"
            // todo: for using 'home server' login and configuration.
            // ?? 'home server' registration means that they can charge your
            // ?? server instance instead of you needing to set up new payment
            // ?? details and separate login on their server. it also means that
            // ?? your sensitive authentication (password/mfa) is only ever negotiated
            // ?? with a server you trust or control.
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
