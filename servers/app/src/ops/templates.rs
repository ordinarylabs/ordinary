use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{MatchedPath, Path, Request, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use reqwest::header::CONTENT_TYPE;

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

    if let Some(idx) = state.route_map.get(matched_path.as_str()) {
        if let Some(template) = state.templates.get(*idx) {
            match template
                .render(req.uri().path().into(), req.headers().clone(), params)
                .await
            {
                Ok((mime, res)) => return (StatusCode::OK, [(CONTENT_TYPE, mime)], res),
                Err(err) => println!("{err}"),
            }
        }
    } else {
        println!("no template for route '{:?}'", matched_path);
    }

    (
        StatusCode::INTERNAL_SERVER_ERROR,
        [(CONTENT_TYPE, "application/octet-stream".into())],
        Bytes::new(),
    )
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

    if let Some(template) = state.templates.get(idx as usize) {
        match template.query(path, req.headers().clone(), params).await {
            Ok(res) => return (StatusCode::OK, res),
            Err(err) => {
                println!("{err}")
            }
        }
    } else {
        println!("no template for index '{idx}'");
    }
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}
