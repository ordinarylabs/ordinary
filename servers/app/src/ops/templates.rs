use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{MatchedPath, Path, Request, State};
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
    let params = match req.uri().query() {
        Some(p) => Some(p.to_string()),
        None => None,
    };

    let (tx, rx) = oneshot::channel();

    if let Err(err) = state.templates_tx.send((
        TemplateOp::Render(
            matched_path.as_str().to_string(),
            req.uri().path().into(),
            req.headers().clone(),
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
pub async fn query(
    State(state): State<Arc<crate::AppState>>,
    Path((idx, path)): Path<(u8, String)>,
    req: Request,
) -> impl IntoResponse {
    let params = match req.uri().query() {
        Some(p) => Some(p.to_string()),
        None => None,
    };

    let (tx, rx) = oneshot::channel();

    if let Err(err) = state.templates_tx.send((
        TemplateOp::Query(idx, path, req.headers().clone(), params),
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
