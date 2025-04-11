mod handlers;

use std::collections::BTreeMap;

use axum::Router;
use axum::routing::put;

use tokio::net::TcpListener;
use tower_http::services::ServeDir;

use startmeup::Plugin;
use stencilr::Template;
use stewball::{Storage, cbwaw::Auth};

#[derive(Clone)]
struct State {
    auth: Auth,
    storage: Storage,
    plugins: BTreeMap<String, Plugin>,
    templates: BTreeMap<String, Template>,
}

pub async fn start(
    listener: TcpListener,
    assets_dir: &str,
    auth: Auth,
    storage: Storage,
    plugins: BTreeMap<String, Plugin>,
    templates: BTreeMap<String, Template>,
) -> Result<(), Box<dyn std::error::Error>> {
    let state = State {
        auth,
        storage,
        plugins,
        templates,
    };

    let service = Router::new()
        .fallback_service(ServeDir::new(assets_dir).append_index_html_on_directories(true))
        .route("/registration_start", put(handlers::registration_start))
        .route("/registration_finish", put(handlers::registration_finish))
        .route("/login_start", put(handlers::login_start))
        .route("/login_finish", put(handlers::login_finish))
        .route("/access_get", put(handlers::access_get))
        .route("/group_create", put(handlers::group_create))
        .route("/group_assign", put(handlers::group_assign))
        .route("/storage_put", put(handlers::storage_put))
        .route("/storage_query", put(handlers::storage_query))
        .route("/storage_delete", put(handlers::storage_delete))
        .route("/execute/{plugin}", put(handlers::execute))
        .route("/process/{template}", put(handlers::process))
        .with_state(state);

    axum::serve(listener, service).await?;

    Ok(())
}
