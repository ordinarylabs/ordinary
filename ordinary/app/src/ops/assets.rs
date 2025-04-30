use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;

#[axum::debug_handler]
pub async fn get(
    State(state): State<Arc<crate::AppState>>,
    Path(path): Path<String>,
    // req: Request,
) -> impl IntoResponse {
    // let headers = req.headers();
    // // do stuff with headers?

    // if let Some(query) = req.uri().query() {
    //     // do stuff with query?
    // }

    // match state.storage.get_asset(&path) {
    //     Ok(v) => {
    //         // plug in the headers for this file type
    //         (StatusCode::OK, v)
    //     }
    //     Err(e) => {
    //         log::error!("{e}");
    //         (StatusCode::NOT_FOUND, Bytes::new())
    //     }
    // }
    (StatusCode::OK, Bytes::new())
}
