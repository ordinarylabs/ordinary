use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{MatchedPath, Path, Request, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Redirect};
use axum_extra::extract::CookieJar;

use base64::{engine::general_purpose::STANDARD as b64, Engine as B64Engine};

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
                        // todo: when server-render caching is implemented, make this only computed on cache
                        let etag = b64.encode(blake3::hash(&res[..]).as_bytes());

                        if let Some(if_none_match) = req.headers().get(header::IF_NONE_MATCH)
                            && let Ok(etag_check) = if_none_match.to_str()
                            && etag.as_str() == etag_check
                        {
                            return Ok(match &template.cache_control {
                                Some(cc) => (
                                    StatusCode::NOT_MODIFIED,
                                    [
                                        (header::ETAG, etag.as_str()),
                                        (header::CACHE_CONTROL, cc.as_str()),
                                    ],
                                )
                                    .into_response(),
                                None => (StatusCode::NOT_MODIFIED, [(header::ETAG, etag.as_str())])
                                    .into_response(),
                            });
                        }

                        return Ok(match &template.cache_control {
                            Some(cc) => (
                                StatusCode::OK,
                                [
                                    (CONTENT_TYPE, template.config.mime.as_str()),
                                    (header::ETAG, etag.as_str()),
                                    (header::CACHE_CONTROL, cc.as_str()),
                                ],
                                res,
                            )
                                .into_response(),
                            None => (
                                StatusCode::OK,
                                [
                                    (CONTENT_TYPE, template.config.mime.as_str()),
                                    (header::ETAG, etag.as_str()),
                                ],
                                res,
                            )
                                .into_response(),
                        });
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
