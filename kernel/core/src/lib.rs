use tokio::net::TcpListener;

use axum::Router;
use axum::routing::put;

mod handlers;

#[derive(Clone)]
struct KernelState {}

pub async fn start() -> Result<(), Box<dyn std::error::Error>> {
    let state = KernelState {};

    let service = Router::new()
        .route("/spawn", put(handlers::spawn))
        .with_state(state);

    let listener = TcpListener::bind("0.0.0.0:8080").await.unwrap();
    axum::serve(listener, service).await?;

    Ok(())
}
