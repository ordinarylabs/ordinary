use axum::Json;
use gobetween::IntegrationConfig;
use insightful::MonitorConfig;
use serde::Serialize;
use skyhook::{App, AppConfig};
use startmeup::ActionConfig;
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
    let config: AppConfig = toml::from_str(&body).unwrap();
    let name = config.domain.clone();

    if let Ok(app) = App::new(config) {
        let app = Arc::new(app);

        let mut apps = state.apps.lock();

        if apps.contains_key(&name) {
            return (StatusCode::CONFLICT, Bytes::new());
        }

        let app_clone = app.clone();

        let handle = std::thread::spawn(|| {
            if let Ok(rt) = tokio::runtime::Runtime::new() {
                rt.block_on(async move {
                    if let Ok(listener) = TcpListener::bind(format!("0.0.0.0:0")).await {
                        println!(
                            "{} running on port: {}",
                            app_clone.config.domain,
                            listener.local_addr().unwrap()
                        );

                        if let Err(err) = app_clone.start(listener).await {
                            println!("{err}");
                        }
                    }
                });
            }
        });

        apps.insert(name, (handle, app));
        drop(apps);

        return (StatusCode::OK, Bytes::new());
    }

    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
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
    action_configs: Vec<ActionConfig>,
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
