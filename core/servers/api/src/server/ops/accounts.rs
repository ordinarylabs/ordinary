// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use hyper::HeaderMap;

use crate::server::{ADMIN, ROOT};
use serde::Deserialize;
use std::sync::Arc;
use utoipa::IntoParams;

#[derive(Deserialize, IntoParams)]
pub struct Params {
    d: String,
}

#[utoipa::path(
        put,
        path = "/accounts/invite",
        tags = [ADMIN, ROOT],
        params(Params),
        request_body(content = [u8], content_type = "application/octet-stream"),
        responses(
            (status = 401, description = "unauthorized for operation"),
            (status = 200, description = "invite token as bytes", body = [u8]),
        ),
        security(
            ("access" = []),
        ),
)]
pub async fn invite(
    State(state): State<Arc<crate::server::OrdinaryApiServerState>>,
    Query(Params { d }): Query<Params>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let domain = d;

    let span = tracing::info_span!("admin");
    let span = span.in_scope(|| tracing::info_span!("accounts"));
    let span = span.in_scope(|| tracing::info_span!("invite"));

    span.in_scope(|| {
        let account = match crate::server::check_ordinary_auth(&state, &headers, 0, &domain) {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        tracing::info!("inviting");

        let Some(invite_config) = &state.auth.config.invite else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };

        let Some(claims) = &invite_config.claims else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };

        let mut builder = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
        let mut builder_vec = builder.start_vector();

        let Ok(claims_reader) = flexbuffers::Reader::get_root(&body[..]) else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };

        let claims_vec = claims_reader.as_vector();

        // gap for system claims
        builder_vec.push(());

        for claim in claims {
            if claim.idx == 1 {
                builder_vec.push(claims_vec.idx(0).as_str());
            } else if claim.idx == 2 {
                builder_vec.push(domain.as_str());
            } else if claim.idx == 3
                && let Err(err) = claim
                    .kind
                    .copy_to(&claims_vec.idx(1), &mut builder_vec, None)
            {
                tracing::error!(%err);
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        }

        builder_vec.end_vector();

        match state
            .auth
            .api_invite_get(&domain, &account, Some(builder.view()))
        {
            Ok(v) => (StatusCode::OK, v).into_response(),
            Err(err) => {
                tracing::error!(%err);
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        }
    })
}

#[utoipa::path(
        get,
        path = "/accounts",
        tags = [ADMIN, ROOT],
        params(Params),
        request_body(content = [u8], content_type = "application/octet-stream"),
        responses(
            (status = 401, description = "unauthorized for operation"),
            (status = 200, description = "accounts list as flexbuffer bytes", body = [u8]),
        ),
        security(
            ("access" = []),
        ),
)]
pub async fn list(
    State(state): State<Arc<crate::server::OrdinaryApiServerState>>,
    Query(Params { d }): Query<Params>,
    headers: HeaderMap,
    _body: Bytes,
) -> impl IntoResponse {
    let domain = d;

    let span = tracing::info_span!("admin");
    let span = span.in_scope(|| tracing::info_span!("accounts"));
    let span = span.in_scope(|| tracing::info_span!("list"));

    span.in_scope(|| {
        tracing::info!("listing");

        let _account = match crate::server::check_ordinary_auth(&state, &headers, 1, &domain) {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        // todo: list all API accounts

        (StatusCode::OK, Bytes::new()).into_response()
    })
}

#[utoipa::path(
    put,
    path = "/accounts/delete",
    tags = [ADMIN, ROOT],
    params(Params),
    request_body(content = [u8], content_type = "application/octet-stream"),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "successfully deleted account"),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn delete(
    State(state): State<Arc<crate::server::OrdinaryApiServerState>>,
    Query(Params { d }): Query<Params>,
    headers: HeaderMap,
    _body: Bytes,
) -> impl IntoResponse {
    let domain = d;

    let span = tracing::info_span!("admin");
    let span = span.in_scope(|| tracing::info_span!("accounts"));
    let span = span.in_scope(|| tracing::info_span!("delete"));

    span.in_scope(|| {
        tracing::info!("deleting");

        let _account = match crate::server::check_ordinary_auth(&state, &headers, 0, &domain) {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        // todo: delete API account

        StatusCode::OK.into_response()
    })
}
