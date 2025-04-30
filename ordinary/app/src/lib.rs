mod ops;

use std::path::Path;
use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, put};

use bytes::Bytes;
use gobetween::{Integration, IntegrationConfig};
use stewball::cbwaw::AuthConfig;
use stewball::{ModelConfig, StorageConfig};
use tokio::net::TcpListener;

use insightful::{Monitor, MonitorConfig};
use serde::{Deserialize, Serialize};
use startmeup::{Engine, Extension, ExtensionConfig};
use stencilr::{Template, TemplateConfig};
use stewball::{Storage, cbwaw::Auth};

use stewball::{
    cbwaw::{DefaultCipherSuite, OsRng, ServerSetup},
    saferlmdb::{self, EnvBuilder},
};

pub(crate) enum TemplateOp {
    Query,
    Render,
}

#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct Asset(String, Vec<u8>);

pub struct App {
    pub config: AppConfig,
    state: Arc<AppState>,
    integrations_rx: flume::Receiver<(u8, Bytes, oneshot::Sender<Bytes>)>,
    extensions_rx: flume::Receiver<(u8, Bytes, oneshot::Sender<Bytes>)>,
    templates_rx: flume::Receiver<(TemplateOp, u8, Bytes, oneshot::Sender<Bytes>)>,
}

#[derive(Deserialize, Serialize)]
pub struct AppConfig {
    pub domain: String,
    pub models: Option<Vec<ModelConfig>>,
    pub integrations: Option<Vec<IntegrationConfig>>,
    pub extensions: Option<Vec<ExtensionConfig>>,
    pub templates: Option<Vec<TemplateConfig>>,
}

struct AppState {
    reflection: String,

    auth: Arc<Auth>,
    monitor: Arc<Monitor>,
    storage: Arc<Storage>,
    integrations_tx: flume::Sender<(u8, Bytes, oneshot::Sender<Bytes>)>,
    extensions_tx: flume::Sender<(u8, Bytes, oneshot::Sender<Bytes>)>,
    templates_tx: flume::Sender<(TemplateOp, u8, Bytes, oneshot::Sender<Bytes>)>,
}

impl AppState {
    pub fn get_asset_as_response(
        &self,
        path: &str,
    ) -> Result<impl IntoResponse, impl IntoResponse> {
        if let Ok(asset) = self.storage.get_asset(path) {
            if let Ok(reader) = flexbuffers::Reader::get_root(&asset[..]) {
                if let Ok(Asset(mime, content)) = Asset::deserialize(reader) {
                    if let Ok(mime) = HeaderValue::from_str(&mime) {
                        return Ok((StatusCode::OK, [(header::CONTENT_TYPE, mime)], content));
                    }
                }
            }

            return Err((StatusCode::INTERNAL_SERVER_ERROR, vec![]));
        } else {
            return Err((StatusCode::NOT_FOUND, vec![]));
        }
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
            config.domain.clone(),
            AuthConfig {},
            b"TODO: replace",
            [0u8; 32], // todo: replace
            env.clone(),
            opaque,
        )?);

        let storage = Arc::new(stewball::Storage::new(
            StorageConfig { models: vec![] },
            [0u8; 32], // todo: replace
            env.clone(),
            auth.clone(),
        )?);

        let monitor = Arc::new(Monitor::new(MonitorConfig {}, env)?);

        let (integrations_tx, integrations_rx) = flume::unbounded();
        let (extensions_tx, extensions_rx) = flume::unbounded();
        let (templates_tx, templates_rx) = flume::unbounded();

        let reflection = toml::to_string(&config)?;

        Ok(App {
            config,
            state: Arc::new(AppState {
                reflection,
                auth,
                monitor,
                storage,
                integrations_tx,
                extensions_tx,
                templates_tx,
            }),
            integrations_rx,
            extensions_rx,
            templates_rx,
        })
    }

    pub fn put_asset(&self, path: &str, content: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
        let asset = if let Some(ext) = Path::new(path).extension() {
            let mime = match ext.to_str() {
                Some("html") => mime::TEXT_HTML_UTF_8,
                _ => return Err("unsupported file type".into()),
            };

            Asset(mime.as_ref().to_string(), content.into())
        } else {
            Asset(
                mime::APPLICATION_OCTET_STREAM.as_ref().to_string(),
                content.into(),
            )
        };

        let mut serializer = flexbuffers::FlexbufferSerializer::new();
        asset.serialize(&mut serializer)?;

        self.state
            .storage
            .put_asset(path, Bytes::copy_from_slice(serializer.view()))?;

        Ok(())
    }

    async fn integrations_task(
        integrations: Vec<Integration>,
        rx: flume::Receiver<(u8, Bytes, oneshot::Sender<Bytes>)>,
    ) {
        let max_idx = integrations.len() as u8;

        while let Ok((idx, payload, send_back)) = rx.recv_async().await {
            if idx > max_idx {
                log::error!("out of range for integrations");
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

    async fn extensions_task(
        extensions: Vec<Extension>,
        rx: flume::Receiver<(u8, Bytes, oneshot::Sender<Bytes>)>,
    ) {
        let max_idx = extensions.len() as u8;

        while let Ok((idx, payload, send_back)) = rx.recv_async().await {
            if idx > max_idx {
                log::error!("out of range for extensions")
            } else {
                let extension = &extensions[idx as usize];

                match extension.execute(&payload.into()) {
                    Ok(result) => {
                        if let Err(err) = send_back.send(result) {
                            log::error!("{err}")
                        }
                    }
                    Err(err) => log::error!("{err}"),
                }
            }
        }
    }

    async fn templates_task(
        templates: Vec<Template>,
        rx: flume::Receiver<(TemplateOp, u8, Bytes, oneshot::Sender<Bytes>)>,
    ) {
        let max_idx = templates.len() as u8;

        while let Ok((opt, idx, payload, send_back)) = rx.recv_async().await {
            if idx > max_idx {
                log::error!("out of range for templates")
            } else {
                let template = &templates[idx as usize];

                let res = match opt {
                    TemplateOp::Query => template.query(payload).await,
                    TemplateOp::Render => template.render(payload).await,
                };

                match res {
                    Ok(res) => {
                        if let Err(err) = send_back.send(res) {
                            log::error!("{err}");
                        }
                    }
                    Err(err) => log::error!("{err}"),
                }
            }
        }
    }

    pub async fn start(&self, listener: TcpListener) -> Result<(), Box<dyn std::error::Error>> {
        let mut integrations = vec![];
        let mut extensions = vec![];
        let mut templates = vec![];

        if let Some(integration_configs) = self.config.integrations.clone() {
            for config in integration_configs {
                if let Ok(integration) = Integration::new(config) {
                    integrations.push(integration);
                }
            }
        }

        let engine = Engine::default();

        if let Some(extension_configs) = self.config.extensions.clone() {
            for config in extension_configs {
                let storage = self.state.storage.clone();

                if let Ok(extension) = Extension::new(
                    &[],
                    engine.clone(),
                    config,
                    storage,
                    self.state.integrations_tx.clone(),
                ) {
                    extensions.push(extension);
                }
            }
        }

        if let Some(template_configs) = self.config.templates.clone() {
            for config in template_configs {
                let storage = self.state.storage.clone();

                if let Ok(template) = Template::new(
                    config,
                    storage,
                    self.state.extensions_tx.clone(),
                    self.state.integrations_tx.clone(),
                ) {
                    templates.push(template);
                }
            }
        }

        let integrations_rx = self.integrations_rx.clone();
        let extensions_rx = self.extensions_rx.clone();
        let templates_rx = self.templates_rx.clone();

        let integrations_task =
            tokio::spawn(
                async move { Self::integrations_task(integrations, integrations_rx).await },
            );
        let extensions_task =
            tokio::spawn(async move { Self::extensions_task(extensions, extensions_rx).await });
        let templates_task =
            tokio::spawn(async move { Self::templates_task(templates, templates_rx).await });

        let mut router = Router::new();

        router = router
            // bare-bones template field queries
            .route("/query", put(ops::templates::query))
            // action extension calls
            .route("/invoke", put(ops::invoke))
            // token
            .route("/access_get", put(ops::access_get))
            // auth
            .route("/registration_start", put(ops::registration::start))
            .route("/registration_finish", put(ops::registration::finish))
            .route("/login_start", put(ops::login::start))
            .route("/login_finish", put(ops::login::finish))
            // display the config of the service
            .route(
                "/reflection",
                get(|State(state): State<Arc<AppState>>| async move {
                    (
                        StatusCode::OK,
                        [("content-type", "text/toml")],
                        bytes::Bytes::copy_from_slice(state.reflection.as_bytes()),
                    )
                }),
            );

        if let Some(template_configs) = self.config.templates.clone() {
            for config in template_configs {
                // todo: transform path to something matchable
                // let path = config.path;

                // // templates
                // router = router.route(&path, get(ops::templates::render));
            }
        }

        // assets
        router = router.route("/assets/{*path}", get(ops::assets::get));

        let service = router.with_state(self.state.clone());

        axum::serve(listener, service).await?;

        integrations_task.await?;
        extensions_task.await?;
        templates_task.await?;

        Ok(())
    }
}
