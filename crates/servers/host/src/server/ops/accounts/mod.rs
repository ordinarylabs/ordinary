// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum_extra::extract::{CookieJar, Query};
use hyper::HeaderMap;

use crate::server::OrdinaryHostServerState;
use ordinary_auth::{OrdinaryAccount, validate_domain};

use crate::server::openapi::{AUTH, HOST, ROOT};
use axum_extra::extract::cookie::{Cookie, SameSite};
use flexbuffers::VectorReader;
use ordinary_server_utils::{Fail, get_bearer_token_as_bytes};
use serde::Deserialize;
use std::sync::Arc;
use time::Duration;
use tracing::{Instrument, instrument};
use utoipa::IntoParams;
use uuid::Uuid;

pub mod oidc;

// todo: make this a wasm ordinary function
#[expect(clippy::unnecessary_wraps)]
fn invite_claims_validator(account: &str, claims: &VectorReader<&[u8]>) -> anyhow::Result<bool> {
    let claims_account = claims.idx(1).as_str();

    Ok(claims_account == account)
}

#[derive(Deserialize, IntoParams)]
pub struct InviteParams {
    /// domain name for the invited user
    #[serde(alias = "d")]
    domain: String,
    /// account name for the invited user
    #[serde(alias = "a")]
    account: String,
    /// permission set for the invited user
    #[serde(alias = "p")]
    #[serde(default)]
    permissions: Vec<u8>,
}

#[utoipa::path(
        get,
        path = "/accounts/invite",
        tags = [AUTH],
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
    State(state): State<Arc<OrdinaryHostServerState>>,
    Query(InviteParams {
        domain,
        account,
        permissions,
    }): Query<InviteParams>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("host");
    let span = span.in_scope(|| tracing::info_span!("accounts"));
    let span = span.in_scope(|| tracing::info_span!("invite"));

    span.in_scope(|| {
        let Some(invite_config) = &state.auth.config.invite else {
            return Err(Fail::NotFound("no invite config found"));
        };

        if invite_config.claims.is_none() {
            return Err(Fail::NotFound("no invite claims found"));
        }

        if !validate_domain(&state.app_domains, domain.as_str())
            && !state.privileged_domains.contains(&domain)
        {
            return Err(Fail::BadRequest("invalid domain".into()));
        }

        let invited_domain = domain;

        let inviter_account = match crate::server::auth::check(&state, &headers, 0, &invited_domain)
        {
            Ok(account) => account,
            Err(code) => return Ok(code.into_response()),
        };

        let domain_exists = state.apps_dir.join(&invited_domain).exists();
        if domain_exists {
            return Err(Fail::Conflict("domain", invited_domain));
        }

        let invited_account_str = account.as_str();
        let invited_account = OrdinaryAccount::Internal(invited_account_str);

        if state.auth.account_exists(&invited_account)? {
            return Err(Fail::Conflict("account", invited_account.to_string()));
        }

        tracing::info!("inviting");

        let mut builder = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
        let mut builder_vec = builder.start_vector();

        // gap for system claims
        builder_vec.push(());

        builder_vec.push(invited_account.to_string().as_str());
        builder_vec.push(invited_domain.as_str());

        let mut perms_vec = builder_vec.start_vector();

        for perm in &permissions {
            perms_vec.push(*perm);
        }

        perms_vec.end_vector();

        builder_vec.end_vector();

        let inviter_domain = if inviter_account == "root" {
            state.domain.clone()
        } else {
            invited_domain
        };

        let res = state.auth.host_create_invite_token(
            &inviter_domain,
            &inviter_account,
            Some(Bytes::copy_from_slice(builder.view())),
        )?;

        Ok((StatusCode::OK, res).into_response())
    })
}

#[utoipa::path(
    post,
    path = "/accounts/registration/start",
    tag = AUTH,
    description = "
Extended [OPAQUE Key Exchange](https://datatracker.ietf.org/doc/rfc9807/) Registration Start

request body:
- 1.....`body[0]`: account name length
- <=255.`body[1..=body[0]]`: account name
- 32....`body[body[0] + 1..=body[0] + 32]`: client registration start for [OPAQUE Key Exchange](https://datatracker.ietf.org/doc/rfc9807/)
",
    request_body(
        content = [u8],
        content_type = "application/octet-stream",
    ),
    responses(
        (status = 500, description = "registration start error"),
        (
            status = 200,
            body = [u8],
            description = "
response body:
- 64 `body[0..=64]`: server registration start for [OPAQUE Key Exchange](https://datatracker.ietf.org/doc/rfc9807/)
            ",
        ),
    ),
    security(
        ("invite" = []),
    ),
)]
pub async fn registration_start(
    State(state): State<Arc<OrdinaryHostServerState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("auth");

    span.in_scope(|| {
        let Ok(invite_token) = get_bearer_token_as_bytes(&headers) else {
            return Err(Fail::Unauthorized("failed to get invite token as bytes"));
        };

        let checked_claims = state.auth.verify_invited_token(invite_token.as_ref())?;

        let invited_domain = checked_claims.0.idx(2).as_str();

        let domain_exists = state.apps_dir.join(invited_domain).exists();
        if domain_exists {
            return Err(Fail::Conflict("domain", invited_domain.into()));
        }

        let res = state.auth.registration_start(
            &body,
            None,
            Some(invite_claims_validator),
            Some(checked_claims),
        )?;

        Ok((StatusCode::OK, res).into_response())
    })
}

#[utoipa::path(
    post,
    path = "/accounts/registration/finish",
    tag = AUTH,
    description = "
Extended [OPAQUE Key Exchange](https://datatracker.ietf.org/doc/rfc9807/) Registration Finish

request body:
- 1.....`body[0]`: account name length
- <=255.`body[1..=body[0]]`: account name
- 32....`body[body[0] + 1..=body[0] + 32]`: ephemeral client public `X25519` key (for encrypting MFA secret and recovery codes)
- 192...`body[body[0] + 1 + 32..]`: client registration finish for [OPAQUE Key Exchange](https://datatracker.ietf.org/doc/rfc9807/)
    ",
    request_body(
        content = [u8],
        content_type = "application/octet-stream",
    ),
    responses(
        (status = 500, description = "registration finish error"),
        (
            status = 200,
            body = [u8],
            description = "
TOTP MFA secret and recovery codes encrypted, together, using
`XChaCha20Poly1305` with an ephemeral `X25519` shared secret.

---
response body:
- 20 `body[0..<20]`: (encrypted) TOTP MFA secret
- 55 `body[20..<75]`: (encrypted) recovery codes (5 codes each 11 chars)
- 16 `body[75..<91]`: `Poly1305` MAC
- 24 `body[91..<115]`: extended 192 bit nonce
- 32 `body[115..<147]`: ephemeral server public `X25519` key
            ",
        ),
    ),
)]
pub async fn registration_finish(
    State(state): State<Arc<OrdinaryHostServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("auth");

    async {
        let (v, _account_id, account_bytes, invite_claims) =
            state.auth.registration_finish(&body, None, None)?;

        if let Some(invite_claims) = invite_claims {
            state
                .set_claims(&account_bytes, invite_claims.as_ref())
                .await;
        }

        Ok((StatusCode::OK, v).into_response())
    }
    .instrument(span)
    .await
}

#[utoipa::path(
    post,
    path = "/accounts/login/start",
    tag = AUTH,
    description = "
Extended [OPAQUE Key Exchange](https://datatracker.ietf.org/doc/rfc9807/) Login Start

request body:
- 1.....`body[0]`: account name length
- <=255.`body[1..=body[0]]`: account name
- 96....`body[body[0] + 1..=body[0] + 32]`: client login start for [OPAQUE Key Exchange](https://datatracker.ietf.org/doc/rfc9807/)
",
    request_body(
        content = [u8],
        content_type = "application/octet-stream",
    ),
    responses(
        (status = 500, description = "login start error"),
        (
            status = 200,
            body = [u8],
            description = "
response body:
- 320 `body[0..=320]`: server login start for [OPAQUE Key Exchange](https://datatracker.ietf.org/doc/rfc9807/)
            ",
        ),
    ),
)]
#[instrument(name = "auth" skip_all)]
pub async fn login_start(
    State(state): State<Arc<OrdinaryHostServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let res = state.auth.login_start(&body)?;
    Ok((StatusCode::OK, res))
}

#[utoipa::path(
    post,
    path = "/accounts/login/finish",
    tag = AUTH,
    description = "
Extended [OPAQUE Key Exchange](https://datatracker.ietf.org/doc/rfc9807/) Login Finish

`Ed25519` client verifying key and `SHA-256` hashed TOTP MFA code, encrypted, together,
using `XChaCha20Poly1305` with the `OPAQUE` session key, in order to bind
those components to the successful OPAQUE result.

request body:
- 1.....`body[0]`: account name length
- <=255.`body[1..=body[0]]`: account name
- 32....`body[body[0] + 1..=body[0] + 32]`: (encrypted) client `Ed25519` verifying key
- 32....`body[body[0] + 1 + 32..=body[0] + 64]`: (encrypted) `SHA-256` hash of the TOTP MFA code
- 16....`body[body[0] + 1 + 64..=body[0] + 80]`: `Ploy1305` MAC
- 24....`body[body[0] + 1 + 80..=body[0] + 104]`: extended 192 bit nonce
- 64...`body[body[0] + 1 + 104..=body[0] + 172]`: client login finish for [OPAQUE Key Exchange](https://datatracker.ietf.org/doc/rfc9807/)
    ",
    request_body(
        content = [u8],
        content_type = "application/octet-stream",
    ),
    responses(
        (status = 500, description = "login finish error"),
        (
            status = 200,
            body = [u8],
            description = "
encrypted using `XChaCha20Poly1305` with the `OPAQUE` session key, to ensure
the token can only be accessed by the client that successfully generated the
OPAQUE session key.

---
response body:
- n..`body[..-40]`: refresh token bytes
- 16.`body[n..<n + 16]`: `Ploy1305` MAC
- 24.`body[n + 16..<n + 40]`: extended 192 bit nonce
            ",
        ),
    ),
)]
#[instrument(name = "auth" skip_all)]
pub async fn login_finish(
    State(state): State<Arc<OrdinaryHostServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let (res, ..) = state.auth.login_finish(&body, true)?;
    Ok((StatusCode::OK, res))
}

#[utoipa::path(
    get,
    path = "/accounts/access",
    tag = AUTH,
    description = "get an `access_token` with a `refresh_token`",
    responses(
        (status = 500, description = "access token generation error"),
        (status = 401, description = "invalid refresh token"),
        (
            status = 200,
            body = [u8],
            description = "valid access token",
        ),
    ),
    security(
        ("refresh" = []),
    ),
)]
#[instrument(name = "auth" skip_all)]
pub async fn access_get(
    State(state): State<Arc<OrdinaryHostServerState>>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, Fail> {
    let Ok(refresh_token) = get_bearer_token_as_bytes(&headers) else {
        return Err(Fail::Unauthorized("failed to get refresh token as bytes"));
    };

    let res = state.auth.create_access_token(&refresh_token.into())?;
    Ok((StatusCode::OK, res).into_response())
}

#[utoipa::path(
    get,
    path = "/accounts/access/cookies",
    tag = AUTH,
    description = "get an `access_token` with a `refresh_token`",
    responses(
        (status = 500, description = "access token generation error"),
        (status = 401, description = "invalid refresh token"),
        (
            status = 200,
            body = [u8],
            description = "valid access token",
        ),
    ),
    security(
        ("refresh" = []),
    ),
)]
#[instrument(name = "auth" skip_all)]
pub async fn access_cookies(
    State(state): State<Arc<OrdinaryHostServerState>>,
    headers: HeaderMap,
    jar: CookieJar,
) -> Result<impl IntoResponse, Fail> {
    let Ok(refresh_token) = get_bearer_token_as_bytes(&headers) else {
        return Err(Fail::Unauthorized("failed to get refresh token as bytes"));
    };

    let res = state.auth.create_access_token(&refresh_token.into())?;

    let console_name = if state.secure {
        "__Secure-ORDINARY-CONSOLE"
    } else {
        "ORDINARY-CONSOLE"
    };

    let extension_name = if state.secure {
        "__Secure-ORDINARY-EXTENSION"
    } else {
        "ORDINARY-EXTENSION"
    };

    let jar = jar
        .add(
            Cookie::build((console_name, Uuid::new_v4().to_string()))
                .secure(state.secure)
                .http_only(true)
                .path("/console")
                .same_site(SameSite::Strict)
                .max_age(Duration::seconds(i64::from(
                    state.auth.config.access_token.lifetime,
                ))),
        )
        .add(
            Cookie::build((extension_name, Uuid::new_v4().to_string()))
                .secure(state.secure)
                .http_only(true)
                .path("/x")
                .same_site(SameSite::Strict)
                .max_age(Duration::seconds(i64::from(
                    state.auth.config.access_token.lifetime,
                ))),
        );

    Ok((StatusCode::OK, jar, res).into_response())
}

#[instrument(name = "auth" skip_all)]
pub async fn logout(
    State(_state): State<Arc<OrdinaryHostServerState>>,
    _body: Bytes,
) -> impl IntoResponse {
    // todo: add refresh and access tokens to a blocked set

    StatusCode::NOT_IMPLEMENTED
}

#[instrument(name = "auth" skip_all)]
pub async fn logout_cookies(
    State(state): State<Arc<OrdinaryHostServerState>>,
    jar: CookieJar,
    _body: Bytes,
) -> impl IntoResponse {
    let console_name = if state.secure {
        "__Secure-ORDINARY-CONSOLE"
    } else {
        "ORDINARY-CONSOLE"
    };

    let extension_name = if state.secure {
        "__Secure-ORDINARY-EXTENSION"
    } else {
        "ORDINARY-EXTENSION"
    };

    let jar = jar
        .remove(
            Cookie::build(console_name)
                .secure(state.secure)
                .http_only(true)
                .path("/console")
                .same_site(SameSite::Strict),
        )
        .remove(
            Cookie::build(extension_name)
                .secure(state.secure)
                .http_only(true)
                .path("/x")
                .same_site(SameSite::Strict),
        );

    // todo: add refresh and access tokens to a blocked set

    (StatusCode::OK, jar)
}

#[utoipa::path(
        post,
        path = "/accounts/password/reset/login/start",
        tags = [AUTH],
        request_body(
            content = [u8],
            content_type = "application/octet-stream",
        ),
        responses(
            (status = 500, description = "password reset login start error"),
            (status = 200, description = "login start", body = [u8]),
        ),
)]
#[instrument(name = "auth" skip_all)]
pub async fn password_reset_login_start(
    State(state): State<Arc<OrdinaryHostServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let res = state.auth.reset_password_login_start(&body)?;
    Ok((StatusCode::OK, res))
}

#[utoipa::path(
        post,
        path = "/accounts/password/reset/login/finish",
        tags = [AUTH],
        request_body(
            content = [u8],
            content_type = "application/octet-stream",
        ),
        responses(
            (status = 500, description = "password reset login finish error"),
            (status = 200, description = "encrypted password reset token", body = [u8]),
        ),
)]
#[instrument(name = "auth" skip_all)]
pub async fn password_reset_login_finish(
    State(state): State<Arc<OrdinaryHostServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let res = state.auth.reset_password_login_finish(&body)?;
    Ok((StatusCode::OK, res))
}

#[utoipa::path(
        post,
        path = "/accounts/password/reset/registration/start",
        tags = [AUTH],
        request_body(
            content = [u8],
            content_type = "application/octet-stream",
        ),
        responses(
            (status = 500, description = "password reset registration start error"),
            (status = 200, description = "registration start", body = [u8]),
        ),
)]
#[instrument(name = "auth" skip_all)]
pub async fn password_reset_registration_start(
    State(state): State<Arc<OrdinaryHostServerState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let Ok(token) = get_bearer_token_as_bytes(&headers) else {
        return Err(Fail::Unauthorized("failed to get token as bytes"));
    };

    let res = state
        .auth
        .reset_password_registration_start(&body, &token)?;
    Ok((StatusCode::OK, res))
}

#[utoipa::path(
        post,
        path = "/accounts/password/reset/registration/finish",
        tags = [AUTH],
        request_body(
            content = [u8],
            content_type = "application/octet-stream",
        ),
        responses(
            (status = 500, description = "password reset registration finish error"),
            (status = 200, description = "success"),
        ),
)]
#[instrument(name = "auth" skip_all)]
pub async fn password_reset_registration_finish(
    State(state): State<Arc<OrdinaryHostServerState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let Ok(token) = get_bearer_token_as_bytes(&headers) else {
        return Err(Fail::Unauthorized("failed to get token as bytes"));
    };

    state
        .auth
        .reset_password_registration_finish(&body, &token)?;

    Ok(StatusCode::OK)
}

#[utoipa::path(
        post,
        path = "/accounts/password/forgot/start",
        tags = [AUTH],
        request_body(
            content = [u8],
            content_type = "application/octet-stream",
        ),
        responses(
            (status = 500, description = "password forgot start error"),
            (status = 200, description = "registration start", body = [u8]),
        ),
)]
#[instrument(name = "auth" skip_all)]
pub async fn password_forgot_start(
    State(state): State<Arc<OrdinaryHostServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let res = state.auth.forgot_password_start(body)?;
    Ok((StatusCode::OK, res))
}

#[utoipa::path(
        post,
        path = "/accounts/password/forgot/finish",
        tags = [AUTH],
        request_body(
            content = [u8],
            content_type = "application/octet-stream",
        ),
        responses(
            (status = 500, description = "password forgot finish error"),
            (status = 200, description = "success"),
        ),
)]
#[instrument(name = "auth" skip_all)]
pub async fn password_forgot_finish(
    State(state): State<Arc<OrdinaryHostServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    state.auth.forgot_password_finish(body)?;
    Ok(StatusCode::OK)
}

#[utoipa::path(
        post,
        path = "/accounts/mfa/totp/reset/start",
        tags = [AUTH],
        request_body(
            content = [u8],
            content_type = "application/octet-stream",
        ),
        responses(
            (status = 500, description = "MFA TOTP reset start error"),
            (status = 200, description = "login start", body = [u8]),
        ),
)]
#[instrument(name = "auth" skip_all)]
pub async fn mfa_reset_totp_start(
    State(state): State<Arc<OrdinaryHostServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let res = state.auth.reset_totp_mfa_start(&body)?;
    Ok((StatusCode::OK, res))
}

#[utoipa::path(
        post,
        path = "/accounts/mfa/totp/reset/finish",
        tags = [AUTH],
        request_body(
            content = [u8],
            content_type = "application/octet-stream",
        ),
        responses(
            (status = 500, description = "MFA TOTP reset finish error"),
            (status = 200, description = "encrypted MFA secret", body = [u8]),
        ),
)]
#[instrument(name = "auth" skip_all)]
pub async fn mfa_reset_totp_finish(
    State(state): State<Arc<OrdinaryHostServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let res = state.auth.reset_totp_mfa_finish(&body)?;
    Ok((StatusCode::OK, res))
}

#[utoipa::path(
        post,
        path = "/accounts/mfa/totp/lost/start",
        tags = [AUTH],
        request_body(
            content = [u8],
            content_type = "application/octet-stream",
        ),
        responses(
            (status = 500, description = "MFA TOTP lost start error"),
            (status = 200, description = "login start", body = [u8]),
        ),
)]
#[instrument(name = "auth" skip_all)]
pub async fn mfa_lost_totp_start(
    State(state): State<Arc<OrdinaryHostServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let res = state.auth.lost_totp_mfa_start(body)?;
    Ok((StatusCode::OK, res))
}

#[utoipa::path(
        post,
        path = "/accounts/mfa/totp/lost/finish",
        tags = [AUTH],
        request_body(
            content = [u8],
            content_type = "application/octet-stream",
        ),
        responses(
            (status = 500, description = "MFA TOTP lost finish error"),
            (status = 200, description = "encrypted MFA TOTP secret", body = [u8]),
        ),
)]
#[instrument(name = "auth" skip_all)]
pub async fn mfa_lost_totp_finish(
    State(state): State<Arc<OrdinaryHostServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let res = state.auth.lost_totp_mfa_finish(body)?;
    Ok((StatusCode::OK, res))
}

#[utoipa::path(
        post,
        path = "/accounts/recovery-codes/reset/start",
        tags = [AUTH],
        request_body(
            content = [u8],
            content_type = "application/octet-stream",
        ),
        responses(
            (status = 500, description = "recovery codes reset start error"),
            (status = 200, description = "login start", body = [u8]),
        ),
)]
#[instrument(name = "auth" skip_all)]
pub async fn recovery_reset_codes_start(
    State(state): State<Arc<OrdinaryHostServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let res = state.auth.reset_recovery_codes_start(&body)?;
    Ok((StatusCode::OK, res))
}

#[utoipa::path(
        post,
        path = "/accounts/recovery-codes/reset/finish",
        tags = [AUTH],
        request_body(
            content = [u8],
            content_type = "application/octet-stream",
        ),
        responses(
            (status = 500, description = "recovery codes reset finish error"),
            (status = 200, description = "encrypted recovery codes", body = [u8]),
        ),
)]
#[instrument(name = "auth" skip_all)]
pub async fn recovery_reset_codes_finish(
    State(state): State<Arc<OrdinaryHostServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let res = state.auth.reset_recovery_codes_finish(&body)?;
    Ok((StatusCode::OK, res))
}

#[utoipa::path(
        post,
        path = "/accounts/delete/start",
        tags = [AUTH],
        request_body(
            content = [u8],
            content_type = "application/octet-stream",
        ),
        responses(
            (status = 500, description = "delete start error"),
            (status = 200, description = "login start", body = [u8]),
        ),
)]
#[instrument(name = "auth" skip_all)]
pub async fn account_delete_start(
    State(state): State<Arc<OrdinaryHostServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    abort_if_root(&body, "cannot delete root user")?;

    let res = state.auth.delete_account_start(&body)?;

    Ok((StatusCode::OK, res))
}

#[utoipa::path(
        post,
        path = "/accounts/delete/finish",
        tags = [AUTH],
        request_body(
            content = [u8],
            content_type = "application/octet-stream",
        ),
        responses(
            (status = 500, description = "delete finish error"),
            (status = 200, description = "success", body = [u8]),
        ),
)]
#[instrument(name = "auth" skip_all)]
pub async fn account_delete_finish(
    State(state): State<Arc<OrdinaryHostServerState>>,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    abort_if_root(&body, "cannot delete root user")?;

    state.auth.delete_account_finish(&body)?;

    Ok(StatusCode::OK)
}

fn abort_if_root(body: &Bytes, reason: &'static str) -> Result<(), Fail> {
    if body.len() > 4 {
        let account_len = body[0] as usize;
        let raw_account = &body[1..=account_len];
        if let Ok(raw_account_str) = std::str::from_utf8(raw_account)
            && raw_account_str == "root"
        {
            return Err(Fail::Forbidden(reason));
        }
    }

    Ok(())
}

#[derive(Deserialize, IntoParams)]
pub struct Params {
    /// project domain
    #[serde(alias = "d")]
    domain: String,
}

#[utoipa::path(
        get,
        path = "/accounts",
        tags = [HOST, ROOT],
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
    State(state): State<Arc<OrdinaryHostServerState>>,
    Query(Params { domain }): Query<Params>,
    headers: HeaderMap,
    _body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("admin");
    let span = span.in_scope(|| tracing::info_span!("accounts"));
    let span = span.in_scope(|| tracing::info_span!("list"));

    span.in_scope(|| {
        tracing::info!("listing");

        let _account = match crate::server::auth::check(&state, &headers, 1, &domain) {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        // todo: list all API accounts

        (StatusCode::NOT_IMPLEMENTED, Bytes::new()).into_response()
    })
}

#[utoipa::path(
    delete,
    path = "/accounts",
    tags = [HOST, ROOT],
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
    State(state): State<Arc<OrdinaryHostServerState>>,
    Query(Params { domain }): Query<Params>,
    headers: HeaderMap,
    _body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("admin");
    let span = span.in_scope(|| tracing::info_span!("accounts"));
    let span = span.in_scope(|| tracing::info_span!("delete"));

    span.in_scope(|| {
        tracing::info!("deleting");

        let _account = match crate::server::auth::check(&state, &headers, 0, &domain) {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        // todo: delete API account

        StatusCode::NOT_IMPLEMENTED.into_response()
    })
}
