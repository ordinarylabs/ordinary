mod ops;

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::Router;
use axum::routing::{get, put};

use bytes::Bytes;
use gobetween::{Integration, IntegrationConfig};
use stewball::cbwaw::AuthConfig;
use stewball::{ModelConfig, StorageConfig};
use tokio::net::TcpListener;
use tower_http::services::ServeDir;

use insightful::{Monitor, MonitorConfig};
use serde::{Deserialize, Serialize};
use startmeup::Extension;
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
    integration_receiver: flume::Receiver<(u8, Bytes, oneshot::Sender<Bytes>)>,
}

#[derive(Deserialize, Serialize)]
pub struct AppConfig {
    pub domain: String,
    pub models: Vec<ModelConfig>,
    pub integrations: Vec<IntegrationConfig>,
}

struct AppState {
    auth: Arc<Auth>,
    monitor: Arc<Monitor>,
    storage: Arc<Storage>,
    integrations_caller: flume::Sender<(u8, Bytes, oneshot::Sender<Bytes>)>,
    // ** extensions and templates probably need to be stored
    // ** in something persistent so that they can quickly
    // ** recover when rebooted.
    // todo: convert these to Vec and use their idx property
    extensions: Arc<RwLock<BTreeMap<String, Extension>>>,
    templates: Arc<RwLock<BTreeMap<String, Template>>>,
}

impl AppState {
    pub fn insert_extension(&self, extension: Extension) {
        let mut extensions = self.extensions.write();
        extensions.insert(extension.config.name.clone(), extension);
    }

    pub fn insert_template(&self, template: Template) {
        let mut templates = self.templates.write();
        templates.insert(template.config.name.clone(), template);
    }
}

impl App {
    pub fn new(config: AppConfig) -> Result<App, Box<dyn std::error::Error>> {
        let mut rng = OsRng;
        let opaque = ServerSetup::<DefaultCipherSuite>::new(&mut rng);

        std::fs::create_dir_all("./store")?;

        // todo: spin up an integrations pool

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
            config.domain.clone(),
            AuthConfig {},
            b"TODO: replace",
            [0u8; 32], // TODO: replace
            env.clone(),
            opaque,
        )?);

        let storage = Arc::new(stewball::Storage::new(
            config.domain.clone(),
            StorageConfig { models: vec![] },
            [0u8; 32], // todo: replace
            env.clone(),
            auth.clone(),
        )?);

        let monitor = Arc::new(Monitor::new(MonitorConfig {}, env)?);

        let (tx, rx) = flume::unbounded();

        Ok(App {
            config,
            state: Arc::new(AppState {
                auth,
                monitor,
                storage,
                extensions: Arc::new(RwLock::new(BTreeMap::new())),
                templates: Arc::new(RwLock::new(BTreeMap::new())),
                integrations_caller: tx,
            }),
            integration_receiver: rx,
        })
    }

    pub fn insert_extension(&self, extension: Extension) {
        self.state.insert_extension(extension);
    }

    pub fn insert_template(&self, template: Template) {
        self.state.insert_template(template);
    }

    // ?? might be good to run plugins and extensions on their own threads.
    // ?? could make handling back pressure a little easier.

    // index, payload
    async fn integrations_task(
        integrations: Vec<Integration>,
        rx: flume::Receiver<(u8, Bytes, oneshot::Sender<Bytes>)>,
    ) {
        let max_idx = integrations.len() as u8;

        // !! pool connections and initialize clients here

        while let Ok((idx, payload, send_back)) = rx.recv_async().await {
            if idx > max_idx {
                println!("error");
            } else {
                let integration = &integrations[idx as usize];

                if let Ok(result) = integration.flexbuffer(&payload).await {
                    if let Err(err) = send_back.send(result) {
                        println!("{err}");
                    }
                }
            }
        }
    }

    pub async fn start(
        &self,
        assets_dir: &str,
        listener: TcpListener,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut integrations = vec![];

        let mut integration_configs = self.config.integrations.clone();

        integration_configs.sort_by(|a, b| a.idx.cmp(&b.idx));

        for config in integration_configs {
            if let Ok(integration) = Integration::new(config) {
                integrations.push(integration);
            }
        }

        let rx = self.integration_receiver.clone();

        let integration_task =
            tokio::spawn(async move { Self::integrations_task(integrations, rx).await });

        let service = Router::new()
            .fallback_service(ServeDir::new(assets_dir).append_index_html_on_directories(true))
            // to be used for cached and static assets
            .route("/", get(ops::get))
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
            // !! mutable operations should be behind extensions
            .route("/storage_create", put(ops::storage_create))
            .route("/storage_query", put(ops::storage_query))
            .route("/storage_delete", put(ops::storage_delete))
            .route("/invoke/{extension}", put(ops::invoke))
            .route("/process/{template}", put(ops::process))
            .with_state(self.state.clone());

        axum::serve(listener, service).await?;
        integration_task.await?;

        Ok(())
    }
}
