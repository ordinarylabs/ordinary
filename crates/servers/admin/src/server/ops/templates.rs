use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;

use crate::server::{APPLICATION, WrappedApp};
use serde::Deserialize;
use std::sync::Arc;
use utoipa::IntoParams;

#[derive(Deserialize, IntoParams)]
pub struct Params {
    /// project domain
    d: String,
    /// template index in the ordinary.json
    i: u8,
}

#[utoipa::path(
    put,
    path = "/templates",
    tag = APPLICATION,
    request_body(content = [u8], content_type = "application/octet-stream"),
    params(Params),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "upload a template for an application"),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn upload(
    State(state): State<Arc<crate::server::ServerState>>,
    Query(Params { d, i }): Query<Params>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let domain = d;
    let idx = i;

    let span = tracing::info_span!("app", domain);
    let span = span.in_scope(|| tracing::info_span!("template", idx));
    let span = span.in_scope(|| tracing::info_span!("upload"));

    span.in_scope(|| {
        match crate::server::check_ordinary_auth(&state, &headers, 4, &domain) {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        tracing::info!("uploading");

        let apps = state.apps.read();

        if let Some(WrappedApp { app, .. }) = apps.get(&domain) {
            match app.set_template(idx, &body[..]) {
                Ok(name) => {
                    tracing::info!(name, "uploaded");
                    return StatusCode::OK.into_response();
                }
                Err(err) => {
                    tracing::error!(%err, "failed");
                }
            }
        }

        StatusCode::INTERNAL_SERVER_ERROR.into_response()
    })
}
