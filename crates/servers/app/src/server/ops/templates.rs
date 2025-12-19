use axum::body::Bytes;
use axum::extract::{MatchedPath, Path, Request, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Redirect};
use axum_extra::extract::CookieJar;
use std::sync::Arc;
use std::time::SystemTime;

use base64::{engine::general_purpose::STANDARD as b64, Engine as B64Engine};
use chrono::{DateTime, Utc};
use hyper::HeaderMap;

#[allow(clippy::too_many_lines)]
pub async fn get(
    State(state): State<Arc<crate::server::AppState>>,
    jar: CookieJar,
    matched_path: MatchedPath,
    req: Request,
) -> Result<impl IntoResponse, (StatusCode, Redirect)> {
    let span = tracing::info_span!(
        "template",
        i = tracing::field::Empty,
        nm = tracing::field::Empty,
    );

    span.in_scope(|| {
        let params = req.uri().query().map(ToString::to_string);

        let token: Vec<u8>;
        let mut claims = None;

        if let Some(idx) = state.template_route_map.get(matched_path.as_str()) {
            if let Some(template) = state.templates.get(*idx) {
                span.record("i", template.config.idx);
                span.record("nm", &template.config.name);

                if let Some(_check) = &template.config.protected {
                    let cookie_name = if state.secure_cookies {
                        "__Host-ORDINARY-ACCESS-TOKEN"
                    } else {
                        "ORDINARY-ACCESS-TOKEN"
                    };

                    token = if let Some(token) = jar.get(cookie_name) {
                        if let Ok(token) = b64.decode(token.value()) {
                            token
                        } else {
                            return Err((StatusCode::UNAUTHORIZED, Redirect::to("/access")));
                        }
                    } else {
                        return Err((StatusCode::UNAUTHORIZED, Redirect::to("/access")));
                    };

                    match state.auth.verify_access_token(&token) {
                        Ok((_account, real_claims)) => {
                            claims = Some(real_claims);
                        }
                        Err(_) => {
                            return Err((StatusCode::UNAUTHORIZED, Redirect::to("/access")));
                        }
                    }
                }

                match template.render(req.uri().path().into(), params.clone(), None, None, &claims)
                {
                    Ok(res) => {
                        let mut header_map = HeaderMap::new();

                        // todo: when server-render caching is implemented, make this only computed on cache
                        let etag = b64.encode(blake3::hash(&res[..]).as_bytes());

                        if let Ok(etag) = HeaderValue::from_str(etag.as_str()) {
                            header_map.insert(header::ETAG, etag);
                        }

                        if let Some(cache) = &template.config.cache
                            && let Some(expires_s) = cache.http_expires
                        {
                            let now = SystemTime::now();
                            if let Some(future) =
                                now.checked_add(std::time::Duration::from_secs(expires_s))
                                && let Ok(duration_since) =
                                    future.duration_since(SystemTime::UNIX_EPOCH)
                                && let Ok(future_s) = i64::try_from(duration_since.as_secs())
                                && let Some(datetime) = DateTime::<Utc>::from_timestamp(future_s, 0)
                            {
                                let mut date_string = String::new();
                                let formatted = datetime.format("%a, %d %b %Y %H:%M:%S GMT");

                                if formatted.write_to(&mut date_string).is_ok()
                                    && let Ok(expires) = HeaderValue::from_str(date_string.as_str())
                                {
                                    header_map.insert(header::EXPIRES, expires);
                                }
                            }
                        }

                        if let Some(cache_control) = &template.cache_control
                            && let Ok(cache_control) = HeaderValue::from_str(cache_control.as_str())
                        {
                            header_map.insert(header::CACHE_CONTROL, cache_control);
                        }

                        if let Some(if_none_match) = req.headers().get(header::IF_NONE_MATCH)
                            && let Ok(etag_check) = if_none_match.to_str()
                            && etag.as_str() == etag_check
                        {
                            return Ok((StatusCode::NOT_MODIFIED, header_map).into_response());
                        }

                        if let Ok(mime) = HeaderValue::from_str(template.config.mime.as_str()) {
                            header_map.insert(CONTENT_TYPE, mime);
                        }

                        return Ok((StatusCode::OK, header_map, res).into_response());
                    }
                    Err(err) => tracing::error!("{err}"),
                }
            }
        } else {
            tracing::warn!("no template for route '{:?}'", matched_path);
        }

        if let Some(idx) = state.error_template_idx
            && let Some(err_template) = state.templates.get(idx as usize)
        {
            match err_template.render(
                "/error".into(),
                params,
                Some(("no template for this route".into(), 404)),
                None,
                &claims,
            ) {
                Ok(res) => {
                    return Ok((
                        StatusCode::NOT_FOUND,
                        [(CONTENT_TYPE, err_template.config.mime.as_str())],
                        res,
                    )
                        .into_response());
                }
                Err(err) => tracing::error!("{err}"),
            }
        }

        Ok((
            StatusCode::NOT_FOUND,
            [(CONTENT_TYPE, "text/plain".to_string())],
            Bytes::copy_from_slice(b"no template for the specified route"),
        )
            .into_response())
    })
}

pub async fn query(
    State(state): State<Arc<crate::server::AppState>>,
    Path((idx, path)): Path<(u8, String)>,
    req: Request,
) -> impl IntoResponse {
    let span = tracing::info_span!(
        "template",
        i = tracing::field::Empty,
        nm = tracing::field::Empty,
    );

    span.in_scope(|| {
        let token: Vec<u8>;
        let mut claims = None;

        if let Some(template) = state.templates.get(idx as usize) {
            span.record("i", template.config.idx);
            span.record("nm", &template.config.name);

            if let Some(_check) = &template.config.protected
                && let Some(val) = req.headers().get("authorization")
                && let Ok(str_val) = val.to_str()
                && let Some(b64_token) = str_val.strip_prefix("Ordinary ")
                && let Ok(t) = b64.decode(b64_token)
            {
                token = t;
                match state.auth.verify_access_token(&token) {
                    Ok((_account, real_claims)) => {
                        // todo: validate claims against the `_check`
                        claims = Some(real_claims);
                    }
                    Err(err) => {
                        tracing::error!("{err}");
                        return (
                            StatusCode::UNAUTHORIZED,
                            Bytes::copy_from_slice(b"unauthorized"),
                        );
                    }
                }
            }

            let params = req.uri().query().map(ToString::to_string);

            match template.query(path, params, None, None, &claims) {
                Ok(res) => return (StatusCode::OK, res),
                Err(err) => {
                    tracing::error!("{err}");
                }
            }
        } else {
            tracing::warn!("no template for index '{idx}'");
        }
        (StatusCode::NOT_FOUND, Bytes::copy_from_slice(b"not found"))
    })
}
