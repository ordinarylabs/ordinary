mod ops;

use std::collections::BTreeMap;
use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, put};

use bytes::Bytes;
use cbwaw::Auth;
use cbwaw::{DefaultCipherSuite, OsRng, ServerSetup};
use gobetween::Integration;
use ops::assets::get_asset_to_res;
use stewball::ArtifactKind;
use tokio::net::TcpListener;

use configinator::{AccessTokenConfig, AppConfig, AuthConfig, RefreshTokenConfig};
use insightful::{Monitor, MonitorConfig};
use notatype::{ActionOp, ActionRes, ContentObject};
use serde::{Deserialize, Serialize};
use startmeup::{Action, Engine};
use stencilr::Template;
use stewball::Storage;

use stewball::saferlmdb::{self, EnvBuilder};

pub(crate) enum TemplateOp {
    Set(u8, Bytes),
    /// template_idx, path, header map, params
    Query(u8, String, HeaderMap, Option<String>),
    /// matched_path, path, header map, params
    Render(String, String, HeaderMap, Option<String>),
}

pub(crate) enum TemplateRes {
    Set,
    Query(Bytes),
    /// mime and body
    Render(String, Bytes),
}

#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct Asset(String, Vec<u8>);

pub struct App {
    pub config: AppConfig,
    state: Arc<AppState>,
    integrations_rx: flume::Receiver<(u8, Bytes, oneshot::Sender<Bytes>)>,
    actions_rx: flume::Receiver<(ActionOp, oneshot::Sender<ActionRes>)>,
    templates_rx: flume::Receiver<(TemplateOp, oneshot::Sender<TemplateRes>)>,
}

struct AppState {
    reflection: String,

    auth: Arc<Auth>,
    monitor: Arc<Monitor>,
    storage: Arc<Storage>,
    integrations_tx: flume::Sender<(u8, Bytes, oneshot::Sender<Bytes>)>,
    actions_tx: flume::Sender<(ActionOp, oneshot::Sender<ActionRes>)>,
    templates_tx: flume::Sender<(TemplateOp, oneshot::Sender<TemplateRes>)>,
}

impl App {
    pub fn new(config: AppConfig) -> Result<App, Box<dyn std::error::Error>> {
        let mut rng = OsRng;
        let opaque = ServerSetup::<DefaultCipherSuite>::new(&mut rng);

        let (integrations_tx, integrations_rx) = flume::unbounded();
        let (actions_tx, actions_rx) = flume::unbounded();
        let (templates_tx, templates_rx) = flume::unbounded();

        let store_path = format!("./.ordinary/{}", config.domain);

        std::fs::create_dir_all(&store_path)?;

        let env = Arc::new(unsafe {
            let mut env_builder = EnvBuilder::new().unwrap();
            env_builder.set_maxreaders(126).unwrap();
            env_builder.set_mapsize(10485760 * 2).unwrap();
            env_builder.set_maxdbs(8).unwrap();
            env_builder
                .open(&store_path, saferlmdb::open::Flags::empty(), 0o600)
                .unwrap()
        });

        let auth = if let Some(auth) = config.auth.clone() {
            Arc::new(Auth::new(
                config.domain.clone(),
                auth,
                b"TODO: replace",
                [0u8; 32], // todo: replace
                env.clone(),
                opaque,
                actions_tx.clone(),
            )?)
        } else {
            Arc::new(Auth::new(
                config.domain.clone(),
                AuthConfig {
                    refresh_token: RefreshTokenConfig {
                        lifetime: 60 * 60 * 24,
                    },
                    access_token: AccessTokenConfig {
                        lifetime: 60 * 60 * 24,
                        fields: vec![],
                    },
                },
                b"TODO: replace",
                [0u8; 32], // todo: replace
                env.clone(),
                opaque,
                actions_tx.clone(),
            )?)
        };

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
            [0u8; 32], // todo: replace
            env.clone(),
        )?);

        // println!("db_stat: {:#?}", storage.stat()?);

        let monitor = Arc::new(Monitor::new(MonitorConfig {}, env)?);

        let reflection = serde_json::to_string(&config)?;

        Ok(App {
            config,
            state: Arc::new(AppState {
                reflection,
                auth,
                monitor,
                storage,
                integrations_tx,
                actions_tx,
                templates_tx,
            }),
            integrations_rx,
            actions_rx,
            templates_rx,
        })
    }

    pub fn update_content(
        &self,
        objects: Vec<ContentObject>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.state.storage.update_content(objects)?;
        Ok(())
    }

    pub fn put_asset(&self, path: &str, content: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
        let asset = if let Some(ext) = Path::new(path).extension() {
            let mime = match ext.to_str() {
                Some("txt") => mime::TEXT_PLAIN_UTF_8,
                Some("xml") => mime::TEXT_XML,
                Some("html") => mime::TEXT_HTML_UTF_8,
                Some("css") => mime::TEXT_CSS_UTF_8,
                Some("csv") => mime::TEXT_CSV_UTF_8,
                Some("js") => mime::TEXT_JAVASCRIPT,
                Some("png") => mime::IMAGE_PNG,
                Some("gif") => mime::IMAGE_GIF,
                Some("svg") => mime::IMAGE_SVG,
                Some("jpg") | Some("jpeg") => mime::IMAGE_JPEG,
                Some("pdf") => mime::APPLICATION_PDF,
                Some("json") => mime::APPLICATION_JSON,
                Some("wasm") => mime::Mime::from_str("application/wasm")?,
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

    pub fn put_artifact(
        &self,
        pos: u8,
        kind: ArtifactKind,
        content: &[u8],
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.state.storage.put_artifact(pos, kind, content)?;

        Ok(())
    }

    pub fn set_template(&self, pos: u8, bin: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
        let (tx, rx) = oneshot::channel();

        self.state
            .templates_tx
            .send((TemplateOp::Set(pos, Bytes::copy_from_slice(bin)), tx))?;

        rx.recv()?;

        Ok(())
    }

    pub fn set_action(&self, pos: u8, bin: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
        let (tx, rx) = oneshot::channel();

        self.state
            .actions_tx
            .send((ActionOp::Set(pos, Bytes::copy_from_slice(bin)), tx))?;

        rx.recv()?;

        Ok(())
    }

    async fn integrations_task(
        integrations: Vec<Integration>,
        rx: flume::Receiver<(u8, Bytes, oneshot::Sender<Bytes>)>,
    ) {
        let integrations = Arc::new(integrations);
        let max_idx = integrations.len() as u8;

        while let Ok((idx, payload, send_back)) = rx.recv_async().await {
            if idx > max_idx {
                println!("out of range for integrations");
            } else {
                let integrations = integrations.clone();

                tokio::spawn(async move {
                    let integration = &integrations[idx as usize];

                    if let Ok(result) = integration.flexbuffer(&payload).await {
                        if let Err(err) = send_back.send(result) {
                            println!("{err}");
                        }
                    }
                });
            }
        }
    }

    async fn actions_task(
        actions: Vec<Action>,
        rx: flume::Receiver<(ActionOp, oneshot::Sender<ActionRes>)>,
    ) {
        let actions = Arc::new(actions);
        let max_idx = actions.len() as u8;

        while let Ok((op, send_back)) = rx.recv_async().await {
            let actions = actions.clone();

            tokio::spawn(async move {
                let res = match op {
                    ActionOp::Call(idx, payload) => {
                        if idx > max_idx {
                            Err("out of range for actions".into())
                        } else {
                            let action = &actions[idx as usize];

                            match action.execute(&payload.into()) {
                                Ok(result) => Ok(ActionRes::Call(result)),
                                Err(err) => Err(err),
                            }
                        }
                    }
                    ActionOp::Set(idx, bin) => {
                        if idx > max_idx {
                            Err("out of range for action".into())
                        } else {
                            let action = &actions[idx as usize];

                            match action.set_wasm(&bin[..]) {
                                Ok(_) => Ok(ActionRes::Set),
                                Err(err) => Err(err),
                            }
                        }
                    }
                };

                match res {
                    Ok(res) => {
                        if let Err(err) = send_back.send(res) {
                            println!("{err}")
                        }
                    }
                    Err(err) => println!("{err}"),
                }
            });
        }
    }

    async fn templates_task(
        templates: Vec<Template>,
        rx: flume::Receiver<(TemplateOp, oneshot::Sender<TemplateRes>)>,
    ) {
        let mut templates_by_route = BTreeMap::new();

        for template in templates.clone() {
            let template = Arc::new(template);
            templates_by_route.insert(template.config.route.clone(), template);
        }

        let templates = Arc::new(templates);
        let templates_by_route = Arc::new(templates_by_route);

        let max_idx = templates.len() as u8;

        while let Ok((opt, send_back)) = rx.recv_async().await {
            let templates = templates.clone();
            let templates_by_route = templates_by_route.clone();

            tokio::spawn(async move {
                let res = match opt {
                    TemplateOp::Render(matched_path, path, header_map, params) => {
                        if let Some(template) = templates_by_route.get(&matched_path) {
                            match template.render(path, header_map, params).await {
                                Ok((mime, res)) => Ok(TemplateRes::Render(mime, res)),
                                Err(err) => Err(err),
                            }
                        } else {
                            Err("template does not exist for route".into())
                        }
                    }
                    TemplateOp::Query(idx, path, header_map, params) => {
                        if idx > max_idx {
                            Err("out of range for templates".into())
                        } else {
                            let template = &templates[idx as usize];

                            match template.query(path, header_map, params).await {
                                Ok(res) => Ok(TemplateRes::Query(res)),
                                Err(err) => Err(err),
                            }
                        }
                    }
                    TemplateOp::Set(idx, bin) => {
                        if idx > max_idx {
                            Err("out of range for templates".into())
                        } else {
                            let template = &templates[idx as usize];

                            match template.set_wasm(&bin[..]) {
                                Ok(_) => Ok(TemplateRes::Set),
                                Err(err) => Err(err),
                            }
                        }
                    }
                };

                match res {
                    Ok(res) => {
                        if let Err(err) = send_back.send(res) {
                            println!("{err}");
                        }
                    }
                    Err(err) => println!("{err}"),
                }
            });
        }
    }

    pub async fn start(&self, listener: TcpListener) -> Result<(), Box<dyn std::error::Error>> {
        let mut model_map = BTreeMap::new();
        let mut content_map = BTreeMap::new();

        if let Some(models) = &self.config.models {
            for model in models {
                model_map.insert(model.name.clone(), model);
            }
        }

        if let Some(content) = &self.config.content {
            for content_def in &content.definitions {
                content_map.insert(content_def.name.clone(), content_def);
            }
        }

        let mut integrations = vec![];
        let mut actions = vec![];
        let mut templates = vec![];

        if let Some(integration_configs) = self.config.integrations.clone() {
            for config in integration_configs {
                if let Ok(integration) = Integration::new(config) {
                    integrations.push(integration);
                }
            }
        }

        let engine = Engine::default();

        if let Some(action_configs) = self.config.actions.clone() {
            let mut idx = 0;

            for config in action_configs {
                let storage = self.state.storage.clone();

                let src = match storage.get_artifact(idx, ArtifactKind::Action) {
                    Ok(val) => Some(val),
                    Err(err) => {
                        println!("{err}");
                        None
                    }
                };

                if let Ok(action) = Action::new(
                    idx,
                    src,
                    engine.clone(),
                    config,
                    storage,
                    self.state.actions_tx.clone(),
                    self.state.integrations_tx.clone(),
                ) {
                    actions.push(action);
                }

                idx += 1;
            }
        }

        if let Some(template_configs) = self.config.templates.clone() {
            let mut idx = 0;

            for config in template_configs {
                let storage = self.state.storage.clone();

                let src = match storage.get_artifact(idx, ArtifactKind::Template) {
                    Ok(val) => Some(val),
                    Err(err) => {
                        println!("{err}");
                        None
                    }
                };

                match Template::new(
                    idx,
                    src,
                    config,
                    self.state.auth.clone(),
                    &model_map,
                    &content_map,
                    engine.clone(),
                    storage,
                    self.state.actions_tx.clone(),
                    self.state.integrations_tx.clone(),
                ) {
                    Ok(template) => {
                        templates.push(template);
                    }
                    Err(err) => println!("{err}"),
                }

                idx += 1
            }
        }

        let integrations_rx = self.integrations_rx.clone();
        let actions_rx = self.actions_rx.clone();
        let templates_rx = self.templates_rx.clone();

        let integrations_task =
            tokio::spawn(
                async move { Self::integrations_task(integrations, integrations_rx).await },
            );
        let actions_task =
            tokio::spawn(async move { Self::actions_task(actions, actions_rx).await });
        let templates_task =
            tokio::spawn(async move { Self::templates_task(templates, templates_rx).await });

        let mut router = Router::new();

        router = router
            .route(
                "/favicon.ico",
                get(|State(state): State<Arc<AppState>>| async {
                    get_asset_to_res(state, "favicon.ico".into())
                }),
            )
            // bare-bones template data queries
            .route("/query/{idx}/{*path}", get(ops::templates::query))
            // action calls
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
                        [("content-type", "application/json")],
                        state.reflection.clone(),
                    )
                }),
            )
            // todo: allows people to generate code for custom clients
            // todo: and test against endpoints.
            // ?? just returns reflection JSON for now
            .route(
                "/playground",
                get(|State(state): State<Arc<AppState>>| async move {
                    (
                        StatusCode::OK,
                        [("content-type", "application/json")],
                        state.reflection.clone(),
                    )
                }),
            );

        if let Some(template_configs) = self.config.templates.clone() {
            for config in template_configs {
                // templates
                router = router.route(&config.route, get(ops::templates::render));
            }
        }

        // assets
        router = router.route("/assets/{*path}", get(ops::assets::get));

        let service = router.with_state(self.state.clone());

        axum::serve(listener, service).await?;

        integrations_task.await?;
        actions_task.await?;
        templates_task.await?;

        Ok(())
    }
}
