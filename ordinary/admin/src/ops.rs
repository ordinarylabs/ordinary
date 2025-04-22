use skyhook::{App, AppConfig};
use tokio::net::TcpListener;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;

use std::sync::Arc;

#[axum::debug_handler]
pub async fn login_start(
    State(state): State<Arc<crate::AdminState>>,
    body: Bytes,
) -> impl IntoResponse {
    match state.auth.login_start(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn login_finish(
    State(state): State<Arc<crate::AdminState>>,
    body: Bytes,
) -> impl IntoResponse {
    match state.auth.login_finish(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn access_get(
    State(state): State<Arc<crate::AdminState>>,
    body: Bytes,
) -> impl IntoResponse {
    match state.auth.access_get(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn group_create(
    State(state): State<Arc<crate::AdminState>>,
    body: Bytes,
) -> impl IntoResponse {
    match state.auth.group_create(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn group_assign(
    State(state): State<Arc<crate::AdminState>>,
    body: Bytes,
) -> impl IntoResponse {
    match state.auth.group_assign(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn deploy(
    State(state): State<Arc<crate::AdminState>>,
    body: String,
) -> impl IntoResponse {
    // !! config is used to define the shape/bounds of the application.
    // !! the plugins, templates and connections have to be inserted/established
    // !! using individual commands/requests.
    let config: AppConfig = toml::from_str(&body).unwrap();
    let name = config.name.clone();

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
            app_clone.config.name,
            listener.local_addr().unwrap()
        );

        app_clone
            .start("./", listener)
            .await
            .expect("failed to start app")
    });

    apps.insert(name, (handle, app));
    drop(apps);

    (StatusCode::OK, Bytes::new())
}

#[axum::debug_handler]
pub async fn bridge(State(state): State<Arc<crate::AdminState>>, body: Bytes) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn kill(State(state): State<Arc<crate::AdminState>>, body: Bytes) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn install(
    State(state): State<Arc<crate::AdminState>>,
    body: Bytes,
) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn upload(State(state): State<Arc<crate::AdminState>>, body: Bytes) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn erase(State(state): State<Arc<crate::AdminState>>, body: Bytes) -> impl IntoResponse {
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}
