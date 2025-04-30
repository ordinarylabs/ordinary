use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{MatchedPath, Request, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;

use crate::TemplateOp;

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

    // check the matched_path to get template idx

    let path = req.uri().path();

    // pull the variables from the path based on matched path
    // and convert them to flexbuffer representation

    let (tx, rx) = oneshot::channel();

    if let Err(err) = state.templates_tx.send((
        TemplateOp::Render,
        // swap the next two params out for real junk
        0,
        // this needs to be flexbuffer
        bytes::Bytes::new(),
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

#[axum::debug_handler]
pub async fn query(State(state): State<Arc<crate::AppState>>, body: Bytes) -> impl IntoResponse {
    // check the template config and make extension/integration requests and storage queries based on that
    let idx = body[0];

    let (tx, rx) = oneshot::channel();

    if let Err(err) = state.templates_tx.send((
        TemplateOp::Query,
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
