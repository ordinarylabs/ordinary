use insightful::Monitor;
use serde::{Deserialize, Serialize};
use skyhook::App;
use stewball::cbwaw::{Auth, AuthClient, AuthConfig, DefaultCipherSuite, OsRng, ServerSetup};
use stewball::saferlmdb::{self, EnvBuilder};
use tokio::net::TcpListener;

use axum::Router;
use axum::response::Html;
use axum::routing::{get, put};

use axum::http::StatusCode;
use tokio::task::JoinHandle;

use std::collections::BTreeMap;
use std::fs;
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
    auth: Arc<Auth>,
    config: AdminConfig,
}

#[derive(Deserialize, Serialize)]
pub struct AdminConfig {
    name: String,
}

struct AdminState {
    auth: Arc<Auth>,
    monitor: Arc<Monitor>,
    apps: Arc<Mutex<BTreeMap<String, (JoinHandle<()>, Arc<App>)>>>,
}

impl Admin {
    pub fn init(name: &String, password: &String) -> Result<String, Box<dyn std::error::Error>> {
        let config = AdminConfig { name: name.clone() };
        let config_file = toml::to_string(&config)?;

        let mut rng = OsRng;
        let opaque = ServerSetup::<DefaultCipherSuite>::new(&mut rng);
        let serialized = opaque.serialize();

        fs::create_dir_all(format!("./{}/data", name))?;
        fs::write(format!("./{}/admin.toml", name), config_file)?;
        fs::write(format!("./{}/opaque", name), serialized)?;

        let admin = Admin::new(config)?;

        let (state, reg_start_req) =
            AuthClient::registration_start_req(b"root", password.as_bytes())?;
        let reg_start_res = admin.auth.registration_start(reg_start_req)?;

        let (private_key, reg_finish_req) = AuthClient::registration_finish_req(
            b"root",
            password.as_bytes(),
            &state,
            &reg_start_res,
        )?;
        let reg_finish_res = admin.auth.registration_finish(reg_finish_req)?;

        let (_, qr_code) =
            AuthClient::decrypt_totp_mfa(reg_finish_res, private_key, name.clone(), "root".into())?;

        Ok(qr_code)
    }

    pub fn new(config: AdminConfig) -> Result<Admin, Box<dyn std::error::Error>> {
        let serialized = fs::read(format!("./{}/opaque", config.name))?;
        let opaque = match ServerSetup::<DefaultCipherSuite>::deserialize(&serialized) {
            Ok(o) => o,
            Err(e) => return Err(e.to_string().into()),
        };

        let env = Arc::new(unsafe {
            let mut env_builder = EnvBuilder::new().unwrap();
            env_builder.set_maxreaders(126).unwrap();
            env_builder.set_mapsize(10485760).unwrap();
            env_builder.set_maxdbs(6).unwrap();
            env_builder
                .open(
                    &format!("./{}/data", config.name),
                    saferlmdb::open::Flags::empty(),
                    0o600,
                )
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

        Ok(Admin { config, auth })
    }

    pub async fn start(&self) -> Result<(), Box<dyn std::error::Error>> {
        let state = Arc::new(AdminState {
            auth: self.auth.clone(),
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
            .route("/login_start", put(ops::login_start))
            .route("/login_finish", put(ops::login_finish))
            .route("/access_get", put(ops::access_get))
            .route("/group_create", put(ops::group_create))
            .route("/group_assign", put(ops::group_assign))
            // admin operations
            .route("/deploy", put(ops::deploy))
            .route("/bridge", put(ops::bridge))
            .route("/kill", put(ops::kill))
            .route("/install", put(ops::install))
            .route("/upload", put(ops::upload))
            .route("/erase", put(ops::erase))
            .with_state(state);

        println!("listening on 0.0.0.0:8080");
        let listener = TcpListener::bind("0.0.0.0:8080").await.unwrap();
        axum::serve(listener, service).await?;

        Ok(())
    }
}

pub struct AdminClient {}

impl AdminClient {
    pub fn deploy_req() {}

    pub fn kill_req() {}

    pub fn install_req() {}

    pub fn upload_req() {}

    pub fn erase_req() {}
}
