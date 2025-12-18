use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::http::{header, HeaderValue};
use axum::response::IntoResponse;
use hyper::HeaderMap;

pub async fn get(
    State(state): State<Arc<crate::server::AppState>>,
    Path(path): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    get_asset_to_res(state, path, headers)
}

#[allow(clippy::needless_pass_by_value)]
pub fn get_asset_to_res(
    state: Arc<crate::server::AppState>,
    path: String,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("assets");

    span.in_scope(|| {
        let span = tracing::info_span!("storage");

        span.in_scope(|| {
            if let Ok(asset) = state.storage.get_asset(&path)
                && let Ok(reader) = flexbuffers::Reader::get_root(&asset[..])
            {
                let vec = reader.as_vector();

                let etag = vec.idx(2).as_str();

                if let Some(if_none_match) = headers.get(header::IF_NONE_MATCH)
                    && let Ok(etag_check) = if_none_match.to_str()
                    && etag == etag_check
                    && let Ok(etag) = HeaderValue::from_str(etag)
                {
                    return (StatusCode::NOT_MODIFIED, [(header::ETAG, etag)]).into_response();
                }

                let mime = vec.idx(0).as_str();
                let content = vec.idx(1).as_blob();

                if let Ok(mime) = HeaderValue::from_str(mime)
                    && let Ok(etag) = HeaderValue::from_str(etag)
                {
                    return (
                        StatusCode::OK,
                        // todo: Cache-Control
                        // todo: Last-Modified
                        // todo: Expires
                        [(header::CONTENT_TYPE, mime), (header::ETAG, etag)],
                        bytes::Bytes::copy_from_slice(content.0),
                    )
                        .into_response();
                }
            }

            (StatusCode::NOT_FOUND, bytes::Bytes::new()).into_response()
        })
    })
}
