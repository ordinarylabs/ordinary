mod handlers;
use handlers::reqres;

use axum::routing::any;
use axum::Router;
use tokio::net::TcpListener;
use tower_http::services::ServeDir;

use stewball::{self, Core};

#[derive(Clone)]
struct State {
    core: stewball::Core,
}

fn reqres(state: State, assets_dir: &str) -> Router {
    Router::new()
        .fallback_service(ServeDir::new(assets_dir).append_index_html_on_directories(true))
        .route("/", any(reqres::handler))
        .with_state(state)
}

pub async fn start(
    reqres_listener: TcpListener,
    assets_dir: &str,
    core: Core,
) -> Result<(), Box<dyn std::error::Error>> {
    let state = State { core };

    axum::serve(reqres_listener, reqres(state.clone(), assets_dir)).await?;

    Ok(())
}
