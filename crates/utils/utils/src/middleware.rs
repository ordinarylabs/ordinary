use ahash::AHasher;
use axum::extract::Request;
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use base64::{Engine as B64Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use http_body_util::BodyExt;
use hyper::HeaderMap;
use std::hash::Hasher;

pub async fn http_cache_middleware(
    req_headers: HeaderMap,
    request: Request,
    next: Next,
) -> Response {
    let response = next.run(request).await;
    let (mut parts, body) = response.into_parts();

    let body_bytes = if let Ok(collected) = body.collect().await {
        collected.to_bytes()
    } else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let mut res_headers = HeaderMap::new();

    let mut hasher = AHasher::default();
    hasher.write(body_bytes.as_ref());
    let mut etag_string = b64.encode(hasher.finish().to_be_bytes());

    // todo: push a unique char for each compression
    // todo: format / CONTENT_ENCODING - then remove the 'W/'
    etag_string.insert_str(0, "W/");

    let etag_str = etag_string.as_str();

    // todo: send EXPIRES, CACHE_CONTROL and LAST_MODIFIED

    // todo: compare IF_MODIFIED_SINCE and LAST_MODIFIED

    if let Some(if_none_match) = req_headers.get(header::IF_NONE_MATCH)
        && let Ok(if_none_match_str) = if_none_match.to_str()
        && if_none_match_str == etag_str
    {
        res_headers.insert(header::ETAG, if_none_match.to_owned());

        return (StatusCode::NOT_MODIFIED, res_headers).into_response();
    } else if let Ok(etag_header) = HeaderValue::from_str(etag_str) {
        parts.headers.insert(header::ETAG, etag_header);
    }

    (parts, body_bytes).into_response()
}
