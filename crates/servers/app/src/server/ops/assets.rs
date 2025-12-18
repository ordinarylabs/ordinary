use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::header;
use axum::http::StatusCode;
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
                let last_modified = vec.idx(3).as_str();

                if let Some(if_none_match) = headers.get(header::IF_NONE_MATCH)
                    && let Ok(etag_check) = if_none_match.to_str()
                    && etag == etag_check
                {
                    if let Some(assets) = &state.config.assets
                        && let Some(cache_control) = &assets.internal_cache_control_header_value
                    {
                        return (
                            StatusCode::NOT_MODIFIED,
                            [
                                (header::ETAG, etag),
                                (header::LAST_MODIFIED, last_modified),
                                (header::CACHE_CONTROL, cache_control),
                            ],
                        )
                            .into_response();
                    }

                    return (
                        StatusCode::NOT_MODIFIED,
                        [(header::ETAG, etag), (header::LAST_MODIFIED, last_modified)],
                    )
                        .into_response();
                } else if let Some(if_modified_since) = headers.get(header::IF_MODIFIED_SINCE)
                    && let Ok(if_modified_since_str) = if_modified_since.to_str()
                    && let Ok(if_modified_since_dt) = chrono::NaiveDateTime::parse_from_str(
                        if_modified_since_str,
                        "%a, %d %b %Y %H:%M:%S GMT",
                    )
                    && let Ok(last_modified_dt) = chrono::NaiveDateTime::parse_from_str(
                        last_modified,
                        "%a, %d %b %Y %H:%M:%S GMT",
                    )
                    && if_modified_since_dt.and_utc().timestamp()
                        >= last_modified_dt.and_utc().timestamp()
                {
                    if let Some(assets) = &state.config.assets
                        && let Some(cache_control) = &assets.internal_cache_control_header_value
                    {
                        return (
                            StatusCode::NOT_MODIFIED,
                            [
                                (header::ETAG, etag),
                                (header::LAST_MODIFIED, last_modified),
                                (header::CACHE_CONTROL, cache_control),
                            ],
                        )
                            .into_response();
                    }

                    return (
                        StatusCode::NOT_MODIFIED,
                        [(header::ETAG, etag), (header::LAST_MODIFIED, last_modified)],
                    )
                        .into_response();
                }

                let mime = vec.idx(0).as_str();
                let content = vec.idx(1).as_blob();

                if let Some(assets) = &state.config.assets
                    && let Some(cache_control) = &assets.internal_cache_control_header_value
                {
                    return (
                        StatusCode::OK,
                        // todo: Expires
                        [
                            (header::CONTENT_TYPE, mime),
                            (header::ETAG, etag),
                            (header::LAST_MODIFIED, last_modified),
                            (header::CACHE_CONTROL, cache_control),
                        ],
                        bytes::Bytes::copy_from_slice(content.0),
                    )
                        .into_response();
                }

                return (
                    StatusCode::OK,
                    // todo: Expires
                    [
                        (header::CONTENT_TYPE, mime),
                        (header::ETAG, etag),
                        (header::LAST_MODIFIED, last_modified),
                    ],
                    bytes::Bytes::copy_from_slice(content.0),
                )
                    .into_response();
            }

            StatusCode::NOT_FOUND.into_response()
        })
    })
}
