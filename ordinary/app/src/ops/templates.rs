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

    let token = match headers.get("Authorization") {
        Some(hv) => match hv.to_str() {
            Ok(s) => {
                if s.len() > 7 {
                    Some(String::from(&s[7..]))
                } else {
                    log::error!("invalid authorization header");
                    None
                }
            }
            Err(err) => {
                log::error!("{err}");
                None
            }
        },
        None => None,
    };

    let params = match req.uri().query() {
        Some(p) => Some(p.to_string()),
        None => None,
    };

    let (tx, rx) = oneshot::channel();

    if let Err(err) = state.templates_tx.send((
        TemplateOp::Render(
            matched_path.as_str().to_string(),
            req.uri().path().into(),
            token,
            params,
        ),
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
        TemplateOp::Query(idx, bytes::Bytes::copy_from_slice(&body[..])),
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
