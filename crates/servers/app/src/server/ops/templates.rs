use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{MatchedPath, Path, Request, State};
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::response::IntoResponse;
use axum_extra::extract::CookieJar;

use base64::{Engine as B64Engine, engine::general_purpose::STANDARD as b64};

#[axum::debug_handler]
pub async fn get(
    State(state): State<Arc<crate::server::AppState>>,
    jar: CookieJar,
    matched_path: MatchedPath,
    req: Request,
) -> impl IntoResponse {
    let span = tracing::info_span!(
        "template",
        idx = tracing::field::Empty,
        name = tracing::field::Empty,
    );

    span.in_scope(|| {
        let params = match req.uri().query() {
            Some(p) => Some(p.to_string()),
            None => None,
        };

        let mut claims = None;

        if let Some(idx) = state.template_route_map.get(matched_path.as_str()) {
            if let Some(template) = state.templates.get(*idx) {
                span.record("idx", template.config.idx);
                span.record("name", &template.config.name);

                if let Some(_check) = &template.config.protected {
                    let token = if let Some(token) = jar.get("__Host-ORDINARY-ACCESS-TOKEN") {
                        if let Ok(token) = b64.decode(token.value()) {
                            token
                        } else {
                            return (
                                StatusCode::UNAUTHORIZED,
                                [(CONTENT_TYPE, "text/plain".to_string())],
                                Bytes::new(),
                            );
                        }
                    } else {
                        return (
                            StatusCode::UNAUTHORIZED,
                            [(CONTENT_TYPE, "text/plain".to_string())],
                            Bytes::new(),
                        );
                    };

                    match state.auth.verify_access_token(&token) {
                        Ok(real_claims) => {
                            claims = Some(Bytes::copy_from_slice(real_claims));
                        }
                        Err(err) => {
                            tracing::error!("{err}");
                            return (
                                StatusCode::UNAUTHORIZED,
                                [(CONTENT_TYPE, "text/plain".to_string())],
                                Bytes::new(),
                            );
                        }
                    }
                }

                match template.render(req.uri().path().into(), params.clone(), None, None, &claims)
                {
                    Ok((mime, res)) => {
                        return (StatusCode::OK, [(CONTENT_TYPE, mime)], res);
                    }
                    Err(err) => tracing::error!("{err}"),
                }
            }
        } else {
            tracing::warn!("no template for route '{:?}'", matched_path);
        }

        if let Some(idx) = state.error_template_idx {
            if let Some(err_template) = state.templates.get(idx as usize) {
                match err_template.render(
                    "/error".into(),
                    params,
                    Some(("no template for this route".into(), 404)),
                    None,
                    &claims,
                ) {
                    Ok((mime, res)) => {
                        return (StatusCode::NOT_FOUND, [(CONTENT_TYPE, mime)], res);
                    }
                    Err(err) => tracing::error!("{err}"),
                }
            }
        }

        (
            StatusCode::NOT_FOUND,
            [(CONTENT_TYPE, "text/plain".to_string())],
            Bytes::copy_from_slice(b"no template for the specified route"),
        )
    })
}

#[axum::debug_handler]
pub async fn query(
    State(state): State<Arc<crate::server::AppState>>,
    Path((idx, path)): Path<(u8, String)>,
    req: Request,
) -> impl IntoResponse {
    let span = tracing::info_span!(
        "template",
        idx = tracing::field::Empty,
        name = tracing::field::Empty,
    );

    span.in_scope(|| {
        let mut claims = None;

        if let Some(template) = state.templates.get(idx as usize) {
            span.record("idx", template.config.idx);
            span.record("name", &template.config.name);

            if let Some(_check) = &template.config.protected {
                if let Some(val) = req.headers().get("authorization") {
                    if let Ok(str_val) = val.to_str() {
                        if let Some(b64_token) = str_val.strip_prefix("Ordinary ") {
                            if let Ok(token) = b64.decode(b64_token) {
                                match state.auth.verify_access_token(&token) {
                                    Ok(real_claims) => {
                                        // todo: validate claims against the `_check`

                                        claims = Some(Bytes::copy_from_slice(real_claims));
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
                        }
                    }
                };
            }

            let params = match req.uri().query() {
                Some(p) => Some(p.to_string()),
                None => None,
            };

            match template.query(path, params, None, None, &claims) {
                Ok(res) => return (StatusCode::OK, res),
                Err(err) => {
                    tracing::error!("{err}")
                }
            }
        } else {
            tracing::warn!("no template for index '{idx}'");
        }
        (StatusCode::NOT_FOUND, Bytes::copy_from_slice(b"not found"))
    })
}
