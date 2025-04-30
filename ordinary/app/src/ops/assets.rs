use serde::Deserialize;
use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::http::{HeaderValue, header};
use axum::response::IntoResponse;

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

    if let Ok(asset) = state.storage.get_asset(&path) {
        if let Ok(reader) = flexbuffers::Reader::get_root(&asset[..]) {
            if let Ok(crate::Asset(mime, content)) = crate::Asset::deserialize(reader) {
                if let Ok(mime) = HeaderValue::from_str(&mime) {
                    println!("mime {:?}", mime);
                    return (
                        StatusCode::OK,
                        [(header::CONTENT_TYPE, mime)],
                        bytes::Bytes::copy_from_slice(&content[..]),
                    );
                }
            }
        }

        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            [(
                header::CONTENT_TYPE,
                HeaderValue::from_static(mime::TEXT_HTML_UTF_8.as_ref()),
            )],
            bytes::Bytes::new(),
        );
    } else {
        return (
            StatusCode::NOT_FOUND,
            [(
                header::CONTENT_TYPE,
                HeaderValue::from_static(mime::TEXT_HTML_UTF_8.as_ref()),
            )],
            bytes::Bytes::new(),
        );
    }
}
