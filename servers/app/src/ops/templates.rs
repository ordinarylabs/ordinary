use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{MatchedPath, Path, Request, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use reqwest::header::CONTENT_TYPE;

use base64::{Engine as B64Engine, engine::general_purpose::STANDARD as b64};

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

    if let Some(idx) = state.template_route_map.get(matched_path.as_str()) {
        if let Some(template) = state.templates.get(*idx) {
            if let Some(_check) = &template.config.protected {
                // todo: check cookies
            }

            match template.render(req.uri().path().into(), params.clone(), None, None) {
                Ok((mime, res)) => return (StatusCode::OK, [(CONTENT_TYPE, mime)], res),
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
            ) {
                Ok((mime, res)) => return (StatusCode::NOT_FOUND, [(CONTENT_TYPE, mime)], res),
                Err(err) => tracing::error!("{err}"),
            }
        }
    }

    (
        StatusCode::NOT_FOUND,
        [(CONTENT_TYPE, "text/plain".into())],
        Bytes::copy_from_slice(b"no template for the specified route"),
    )
}

#[axum::debug_handler]
pub async fn query(
    State(state): State<Arc<crate::AppState>>,
    Path((idx, path)): Path<(u8, String)>,
    req: Request,
) -> impl IntoResponse {
    // !! verify token, then fire off the integrations as a first step out here,
    // !! and join them after the query.

    if let Some(template) = state.templates.get(idx as usize) {
        if let Some(_check) = &template.config.protected {
            if let Some(val) = req.headers().get("authorization") {
                if let Ok(str_val) = val.to_str() {
                    if let Some(b64_token) = str_val.strip_prefix("Ordinary ") {
                        if let Ok(token) = b64.decode(b64_token) {
                            match state.auth.verify_access_token(&token) {
                                Ok(real_claims) => {
                                    if let Ok(claims_root) =
                                        flexbuffers::Reader::get_root(real_claims)
                                    {
                                        for field in &state.auth.config.access_token.claims {
                                            // todo: use the check to validate any claims
                                            claims_root.as_vector().idx(field.idx as usize);
                                        }
                                    }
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

        match template.query(path, params, None, None) {
            Ok(res) => return (StatusCode::OK, res),
            Err(err) => {
                tracing::error!("{err}")
            }
        }
    } else {
        tracing::warn!("no template for index '{idx}'");
    }
    (StatusCode::NOT_FOUND, Bytes::copy_from_slice(b"not found"))
}
