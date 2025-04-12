use serde::Deserialize;
use skyhook::App;
use tokio::net::TcpListener;

use axum::Router;
use axum::routing::put;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;

use std::sync::Arc;

pub struct Kernel {
    config: KernelConfig,
}

#[derive(Deserialize)]
pub struct KernelConfig {}

struct KernelState {}

impl Kernel {
    pub fn new(config: Option<String>) -> Result<Kernel, Box<dyn std::error::Error>> {
        let config: KernelConfig = match config {
            Some(c) => toml::from_str(&c)?,
            // default
            None => KernelConfig {},
        };

        Ok(Kernel { config })
    }

    pub async fn start(&self) -> Result<(), Box<dyn std::error::Error>> {
        let state = Arc::new(KernelState {});

        let service = Router::new().route("/spawn", put(spawn)).with_state(state);

        let listener = TcpListener::bind("0.0.0.0:8080").await.unwrap();
        axum::serve(listener, service).await?;

        Ok(())
    }
}

#[axum::debug_handler]
async fn spawn(State(state): State<Arc<crate::KernelState>>, body: Bytes) -> impl IntoResponse {
    tokio::spawn(async move {
        app(None).await.unwrap();
    });

    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

async fn app(config: Option<String>) -> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind(format!("0.0.0.0:0")).await.unwrap();

    let app = App::new(config)?;
    app.start("./", listener).await?;

    Ok(())
}
