// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum_extra::extract::Query;
use hyper::HeaderMap;

use crate::server::{ADMIN, ROOT};
use ordinary_auth::{validate_account, validate_domain};

use serde::Deserialize;
use std::sync::Arc;
use utoipa::IntoParams;

#[derive(Deserialize, IntoParams)]
pub struct InviteParams {
    /// domain name for the invited user
    d: String,
    /// account name for the invited user
    a: String,
    /// permission set for the invited user
    #[serde(default)]
    p: Vec<u8>,
}

#[utoipa::path(
        get,
        path = "/accounts/invite",
        tags = [ADMIN, ROOT],
        params(Params),
        responses(
            (status = 401, description = "unauthorized for operation"),
            (status = 409, description = "account or domain already registered"),
            (status = 200, description = "invite token as bytes", body = [u8]),
        ),
        security(
            ("access" = []),
        ),
)]
pub async fn invite(
    State(state): State<Arc<crate::server::OrdinaryApiServerState>>,
    Query(InviteParams { d, a, p }): Query<InviteParams>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("api");
    let span = span.in_scope(|| tracing::info_span!("accounts"));
    let span = span.in_scope(|| tracing::info_span!("invite"));

    span.in_scope(|| {
        if !validate_domain(&state.app_domains, d.as_str())
            && !state.privileged_domains.contains(&d)
        {
            tracing::error!("invalid domain");
            return StatusCode::BAD_REQUEST.into_response();
        }

        let invited_domain = d;

        let inviter_account =
            match crate::server::check_ordinary_auth(&state, &headers, 0, &invited_domain) {
                Ok(account) => account,
                Err(code) => return code.into_response(),
            };

        let domain_exists = state.apps_dir.join(&invited_domain).exists();
        if domain_exists {
            tracing::warn!(domain = %invited_domain, "exists");
            return StatusCode::CONFLICT.into_response();
        }

        let Ok(invited_account) = validate_account(&a) else {
            tracing::error!("invalid account");
            return StatusCode::BAD_REQUEST.into_response();
        };

        match state.auth.account_exists(&invited_account) {
            Ok(exists) => {
                if exists {
                    tracing::warn!(account = %invited_account, "exists");
                    return StatusCode::CONFLICT.into_response();
                }
            }
            Err(err) => {
                tracing::error!(%err);
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        }

        tracing::info!("inviting");

        let Some(invite_config) = &state.auth.config.invite else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };

        if invite_config.claims.is_none() {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }

        let mut builder = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
        let mut builder_vec = builder.start_vector();

        // gap for system claims
        builder_vec.push(());

        builder_vec.push(invited_account.as_str());
        builder_vec.push(invited_domain.as_str());

        let mut perms_vec = builder_vec.start_vector();

        for perm in &p {
            perms_vec.push(*perm);
        }

        perms_vec.end_vector();

        builder_vec.end_vector();

        let inviter_domain = if inviter_account == "root" {
            state.domain.clone()
        } else {
            invited_domain
        };

        match state.auth.api_invite_get(
            &inviter_domain,
            &inviter_account,
            Some(Bytes::copy_from_slice(builder.view())),
        ) {
            Ok(v) => (StatusCode::OK, v).into_response(),
            Err(err) => {
                tracing::error!(%err);
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        }
    })
}

#[derive(Deserialize, IntoParams)]
pub struct Params {
    d: String,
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
    delete,
    path = "/accounts",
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
