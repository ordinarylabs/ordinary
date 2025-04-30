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
    // check auth header and then add it to payload

    if let Some(params) = req.uri().query() {
        // add param to flexbuffer payload to be sent to query
    }

    // check the matched_path to get template idx

    let path = req.uri().path();

    // pull the variables from the path based on matched path
    // and convert them to flexbuffer representation
    // with the token jammed onto the request
    // if there is an authorization header

    let (tx, rx) = oneshot::channel();

    if let Err(err) = state.templates_tx.send((
        TemplateOp::Render,
        // swap the next two params out for real junk
        0,
        bytes::Bytes::new(),
        tx,
    )) {
        log::error!("{err}");
        return (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new());
    }

    match rx.await {
        // add response headers for mime type
        Ok(v) => (StatusCode::OK, v),
        Err(err) => {
            log::error!("{err}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn query(State(state): State<Arc<crate::AppState>>, body: Bytes) -> impl IntoResponse {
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
