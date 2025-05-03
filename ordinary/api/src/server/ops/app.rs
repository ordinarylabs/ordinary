use axum::Json;
use gobetween::IntegrationConfig;
use insightful::MonitorConfig;
use serde::Serialize;
use skyhook::{App, AppConfig};
use startmeup::ExtensionConfig;
use stencilr::TemplateConfig;
use stewball::StorageConfig;
use tokio::net::TcpListener;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;

use std::sync::Arc;

#[axum::debug_handler]
pub async fn deploy(
    State(state): State<Arc<crate::server::ServerState>>,
    body: String,
) -> impl IntoResponse {
    // !! config is used to define the shape/bounds of the application.
    // !! the plugins, templates and connections have to be inserted/established
    // !! using individual commands/requests.
    let config: AppConfig = toml::from_str(&body).unwrap();
    let name = config.domain.clone();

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
            app_clone.config.domain,
            listener.local_addr().unwrap()
        );

        app_clone
            .start(listener)
            .await
            .expect("failed to start app")
    });

    apps.insert(name, (handle, app));
    drop(apps);

    (StatusCode::OK, Bytes::new())
}

#[derive(Serialize)]
pub struct JsonUser {
    username: String,
    permissions: Vec<u8>,
}

#[derive(Serialize)]
pub struct JsonApp {
    users: Vec<JsonUser>,
    app_config: AppConfig,
    monitor_config: MonitorConfig,
    storage_config: StorageConfig,
    // plugin_configs: Vec<>
    extension_configs: Vec<ExtensionConfig>,
    integration_configs: Vec<IntegrationConfig>,
    template_configs: Vec<TemplateConfig>,
}

#[axum::debug_handler]
pub async fn list(
    State(state): State<Arc<crate::server::ServerState>>,
    body: Bytes,
) -> Json<Vec<JsonApp>> {
    // get the user
    // get the relationship to all apps
    // get all the users for all the apps

    Json(vec![])
}

#[axum::debug_handler]
pub async fn bridge(
    State(state): State<Arc<crate::server::ServerState>>,
    body: Bytes,
) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn kill(
    State(state): State<Arc<crate::server::ServerState>>,
    body: Bytes,
) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn erase(
    State(state): State<Arc<crate::server::ServerState>>,
    body: Bytes,
) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}
