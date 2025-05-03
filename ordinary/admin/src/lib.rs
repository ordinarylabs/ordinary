use insightful::{Monitor, MonitorConfig};
use serde::{Deserialize, Serialize};
use skyhook::App;
use stewball::cbwaw::{Auth, AuthClient, AuthConfig, DefaultCipherSuite, OsRng, ServerSetup};
use stewball::saferlmdb::{self, EnvBuilder};
use tokio::net::TcpListener;

use axum::Router;
use axum::http::{HeaderValue, header};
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
const PUBLIC_ASSETS_LOGO_PNG: &'static [u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/public/assets/logo.png"
));

pub struct Admin {
    auth: Arc<Auth>,
    config: DeploymentEnvConfig,
    state: Arc<AdminState>,
}

#[derive(Deserialize, Serialize)]
pub struct DeploymentEnvConfig {
    name: String,
    port: String,
}

struct AdminState {
    auth: Arc<Auth>,
    monitor: Arc<Monitor>,
    apps: Arc<Mutex<BTreeMap<String, (JoinHandle<()>, Arc<App>)>>>,
}

impl Admin {
    pub fn init(
        env_name: &String,
        port: &String,
        password: &String,
    ) -> Result<String, Box<dyn std::error::Error>> {
        let config = DeploymentEnvConfig {
            name: env_name.clone(),
            port: port.clone(),
        };
        let config_file = toml::to_string(&config)?;

        let mut rng = OsRng;
        let opaque = ServerSetup::<DefaultCipherSuite>::new(&mut rng);
        let serialized = opaque.serialize();

        fs::create_dir_all(format!("./.ordinary/environments/{}/data", env_name))?;
        fs::write(
            format!("./.ordinary/environments/{}/Config.toml", env_name),
            config_file,
        )?;
        fs::write(
            format!("./.ordinary/environments/{}/opaque", env_name),
            serialized,
        )?;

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

        let (_, qr_code) = AuthClient::decrypt_totp_mfa(
            reg_finish_res,
            private_key,
            env_name.clone(),
            "root".into(),
        )?;

        Ok(qr_code)
    }

    pub fn new(config: DeploymentEnvConfig) -> Result<Admin, Box<dyn std::error::Error>> {
        let serialized = fs::read(format!("./.ordinary/environments/{}/opaque", config.name))?;
        let opaque = match ServerSetup::<DefaultCipherSuite>::deserialize(&serialized) {
            Ok(o) => o,
            Err(e) => return Err(e.to_string().into()),
        };

        let env = Arc::new(unsafe {
            let mut env_builder = EnvBuilder::new().unwrap();
            env_builder.set_maxreaders(126).unwrap();
            env_builder.set_mapsize(10485760).unwrap();
            env_builder.set_maxdbs(7).unwrap();
            env_builder
                .open(
                    &format!("./.ordinary/environments/{}/data", config.name),
                    saferlmdb::open::Flags::empty(),
                    0o600,
                )
                .unwrap()
        });

        let auth = Arc::new(Auth::new(
            "admin".into(),
            AuthConfig {},
            b"TODO: replace",
            [0u8; 32], // TODO: replace
            env.clone(),
            opaque,
        )?);

        let state = Arc::new(AdminState {
            auth: auth.clone(),
            monitor: Arc::new(Monitor::new(MonitorConfig {}, env)?),
            apps: Arc::new(Mutex::new(BTreeMap::new())),
        });

        Ok(Admin {
            config,
            auth,
            state,
        })
    }

    pub async fn start(&self) -> Result<(), Box<dyn std::error::Error>> {
        let service = Router::new()
            // console
            .route("/", get(|| async { Html(INDEX_HTML) }))
            .route(
                "/pkg/client.js",
                get(|| async {
                    (
                        StatusCode::OK,
                        [(
                            header::CONTENT_TYPE,
                            HeaderValue::from_static(mime::TEXT_JAVASCRIPT.as_ref()),
                        )],
                        CLIENT_JS,
                    )
                }),
            )
            .route(
                "/pkg/client_bg.wasm",
                get(|| async {
                    (
                        StatusCode::OK,
                        [(header::CONTENT_TYPE, "application/wasm")],
                        CLIENT_BG_WASM,
                    )
                }),
            )
            .route(
                "/assets/logo.png",
                get(|| async {
                    (
                        StatusCode::OK,
                        [(
                            header::CONTENT_TYPE,
                            HeaderValue::from_static(mime::IMAGE_PNG.as_ref()),
                        )],
                        PUBLIC_ASSETS_LOGO_PNG,
                    )
                }),
            )
            // auth ops
            .route("/login_start", put(ops::auth::login_start))
            .route("/login_finish", put(ops::auth::login_finish))
            .route("/logout", put(ops::auth::logout))
            .route("/access_get", put(ops::auth::access_get))
            // user ops
            .route("/user_list", put(ops::user::list))
            .route("/user_create", put(ops::user::create))
            .route("/user_add", put(ops::user::add))
            .route("/user_assign", put(ops::user::assign))
            .route("/user_remove", put(ops::user::remove))
            .route("/user_settings_get", put(ops::user::get_settings))
            .route("/user_settings_put", put(ops::user::put_settings))
            // env config ops
            .route("/config_get", put(ops::config::get))
            .route("/config_put", put(ops::config::put))
            // app ops
            .route("/app_deploy", put(ops::app::deploy))
            .route("/app_list", put(ops::app::list))
            .route("/app_bridge", put(ops::app::bridge))
            .route("/app_kill", put(ops::app::kill))
            .route("/app_erase", put(ops::app::erase))
            // extension ops
            .route("/extension_install", put(ops::extension::install))
            // template ops
            .route("/template_upload", put(ops::template::upload))
            // assets ops
            .route("/assets_write", put(ops::assets::write))
            .with_state(self.state.clone());

        let port = self.config.port.clone();

        println!("listening on http://0.0.0.0:{port}");
        let listener = TcpListener::bind(format!("0.0.0.0:{port}")).await.unwrap();
        axum::serve(listener, service).await?;

        Ok(())
    }
}

pub struct AdminClient {}

impl AdminClient {
    pub async fn login(
        domain: &String,
        username: &String,
        password: &String,
        mfa_code: &String,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let client = reqwest::Client::new();

        let (state, login_start_req) =
            AuthClient::login_start_req(username.as_bytes(), password.as_bytes())?;
        let login_start_res = client
            // todo: determine how to manage HTTPS vs not.
            // todo: can probably have a flag in the client/config.toml
            .put(format!("http://{domain}/login_start"))
            .body(login_start_req)
            .send()
            .await?
            .bytes()
            .await?;

        let (login_finish_req, session_key) = AuthClient::login_finish_req(
            username.as_bytes(),
            password.as_bytes(),
            mfa_code.clone(),
            &state,
            &login_start_res,
        )?;
        let login_finish_res = client
            .put(format!("http://{domain}/login_finish"))
            .body(login_finish_req)
            .send()
            .await?
            .bytes()
            .await?;

        let refresh_token = AuthClient::decrypt_token(login_finish_res, &session_key)?;

        fs::create_dir_all(format!("./.ordinary/clients/{}", domain))?;
        fs::write(
            format!("./.ordinary/clients/{}/refresh_token", domain),
            refresh_token,
        )?;

        Ok(())
    }

    pub fn deploy_req() {}

    pub fn kill_req() {}

    pub fn install_req() {}

    pub fn upload_req() {}

    pub fn erase_req() {}
}
