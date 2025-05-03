mod ops;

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

pub struct ServerState {
    pub auth: Arc<Auth>,
    pub monitor: Arc<Monitor>,
    pub apps: Arc<Mutex<BTreeMap<String, (JoinHandle<()>, Arc<App>)>>>,
}

pub async fn server(
    state: Arc<ServerState>,
    port: String,
) -> Result<(), Box<dyn std::error::Error>> {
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
        .with_state(state);

    println!("listening on http://0.0.0.0:{port}");
    let listener = TcpListener::bind(format!("0.0.0.0:{port}")).await.unwrap();
    axum::serve(listener, service).await?;

    Ok(())
}
