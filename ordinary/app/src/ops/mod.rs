use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{MatchedPath, Path, Request, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;

use crate::TemplateOpt;

pub mod login;
pub mod registration;

#[axum::debug_handler]
pub async fn render(
    State(state): State<Arc<crate::AppState>>,
    matched_path: MatchedPath,
    req: Request,
) -> impl IntoResponse {
    let headers = req.headers();
    // do stuff with headers?

    if let Some(query) = req.uri().query() {
        // do stuff with query?
    }

    let path = req.uri().path();
}

#[axum::debug_handler]
pub async fn get(
    State(state): State<Arc<crate::AppState>>,
    Path(path): Path<String>,
    req: Request,
) -> impl IntoResponse {
    let headers = req.headers();
    // do stuff with headers?

    if let Some(query) = req.uri().query() {
        // do stuff with query?
    }

    match state.storage.get_asset(&path) {
        Ok(v) => {
            // plug in the headers for this file type
            (StatusCode::OK, v)
        }
        Err(e) => {
            log::error!("{e}");
            (StatusCode::NOT_FOUND, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn access_get(
    State(state): State<Arc<crate::AppState>>,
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
pub async fn invoke(State(state): State<Arc<crate::AppState>>, body: Bytes) -> impl IntoResponse {
    let idx = body[0];

    let (tx, rx) = oneshot::channel();

    if let Err(err) = state
        .extensions_tx
        .send((idx, bytes::Bytes::copy_from_slice(&body[1..]), tx))
    {
        log::error!("{err}");
        return (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new());
    }

    match rx.await {
        Ok(v) => (StatusCode::OK, v),
        Err(err) => {
            log::error!("{err}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn query(State(state): State<Arc<crate::AppState>>, body: Bytes) -> impl IntoResponse {
    // check the template config and make extension/integration requests and storage queries based on that
    let idx = body[0];

    let (tx, rx) = oneshot::channel();

    if let Err(err) = state.templates_tx.send((
        TemplateOpt::Data,
        idx,
        bytes::Bytes::copy_from_slice(&body[..]),
        tx,
    )) {
        log::error!("{err}");
        return (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new());
    }

    match rx.await {
        Ok(v) => (StatusCode::OK, v),
        Err(err) => {
            log::error!("{err}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}
