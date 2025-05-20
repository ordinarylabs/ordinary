use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{MatchedPath, Request, State};
use axum::http::{HeaderValue, StatusCode};
use axum::response::IntoResponse;
use reqwest::header::CONTENT_TYPE;

use crate::{TemplateOp, TemplateRes};

#[axum::debug_handler]
pub async fn render(
    State(state): State<Arc<crate::AppState>>,
    matched_path: MatchedPath,
    req: Request,
) -> impl IntoResponse {
    let headers = req.headers();

    // todo: pass headers through as a map
    // todo: and token will be retrieved based on the template
    // todo: config (if cookies selected, check cookies, if
    // todo: authorization selected check authorization).
    let b64_token = match headers.get("authorization") {
        Some(hv) => match hv.to_str() {
            Ok(s) => Some(s.to_string()),
            Err(err) => {
                println!("{err}");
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
            b64_token,
            params,
        ),
        tx,
    )) {
        println!("{err}");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            [(
                CONTENT_TYPE,
                HeaderValue::from_static(mime::APPLICATION_OCTET_STREAM.as_ref()),
            )],
            Bytes::new(),
        );
    }

    match rx.await {
        Ok(res) => {
            if let TemplateRes::Render(mime, payload) = res {
                if let Ok(mime) = HeaderValue::from_str(&mime) {
                    return (StatusCode::OK, [(CONTENT_TYPE, mime)], payload);
                }
            }

            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                [(
                    CONTENT_TYPE,
                    HeaderValue::from_static(mime::APPLICATION_OCTET_STREAM.as_ref()),
                )],
                Bytes::new(),
            );
        }
        Err(err) => {
            println!("{err}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                [(
                    CONTENT_TYPE,
                    HeaderValue::from_static(mime::APPLICATION_OCTET_STREAM.as_ref()),
                )],
                Bytes::new(),
            )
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
        println!("{err}");
        return (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new());
    }

    match rx.await {
        Ok(res) => {
            if let TemplateRes::Query(payload) = res {
                (StatusCode::OK, payload)
            } else {
                (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
            }
        }
        Err(err) => {
            println!("{err}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}
