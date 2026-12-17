// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect};
use axum_extra::extract::CookieJar;
use axum_extra::extract::cookie::{Cookie, SameSite};
use cookie::time::Duration;
use std::sync::Arc;

use base64::{Engine as B64Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use hyper::{HeaderMap, header};
use ordinary_config::AuthConfig;
use ordinary_server_utils::Fail;

fn get_token_from_headers(headers: &HeaderMap) -> Result<Bytes, Fail> {
    if let Some(val) = headers.get(header::AUTHORIZATION)
        && let Ok(str_val) = val.to_str()
        && let Some(b64_token) = str_val.strip_prefix("Bearer ")
        && let Ok(token) = b64.decode(b64_token)
    {
        Ok(Bytes::copy_from_slice(&token))
    } else {
        Err(Fail::Unauthorized("no token"))
    }
}

pub async fn access(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("token", flv = %"fetch");

    span.in_scope(|| {
        let refresh_token = get_token_from_headers(&headers)?;
        let token = state.auth.create_access_token(&refresh_token)?;
        Ok((StatusCode::OK, token).into_response())
    })
}

// ?? evaluate creating read-only tokens to be used for templates ('__Host-' sent on every
// ?? request), and tokens ('__Secure-' to be sent for only specific paths corresponding
// ?? to functions).
fn access_token_cookie(
    jar: CookieJar,
    token: &Bytes,
    auth_config: &AuthConfig,
    secure: bool,
) -> CookieJar {
    let name = if secure {
        tracing::info!("generated host access cookie");
        "__Host-ORDINARY-ACCESS-TOKEN"
    } else {
        tracing::warn!("generated insecure access cookie");
        "ORDINARY-ACCESS-TOKEN"
    };

    jar.add(
        Cookie::build((name, b64.encode(token)))
            .secure(secure)
            .http_only(true)
            .path("/")
            .same_site(SameSite::Strict)
            .max_age(Duration::seconds(i64::from(
                auth_config.access_token.lifetime,
            ))),
    )
}

pub async fn access_cookies(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    jar: CookieJar,
    headers: HeaderMap,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("token", flv = %"cookie");

    span.in_scope(|| {
        let refresh_token = get_token_from_headers(&headers)?;
        let access_token = state.auth.create_access_token(&refresh_token)?;

        let cookie = if state.auth.config.cookies_enabled {
            Some(access_token_cookie(
                jar,
                &access_token,
                &state.auth.config,
                state.secure_cookies,
            ))
        } else {
            None
        };

        Ok((StatusCode::OK, cookie, access_token).into_response())
    })
}

pub async fn access_redirect(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    jar: CookieJar,
) -> Result<(CookieJar, Redirect), Fail> {
    let span = tracing::info_span!("token", flv = %"redirect");

    let cookie_name = if state.secure_cookies {
        "__Secure-ORDINARY-REFRESH-TOKEN"
    } else {
        "ORDINARY-REFRESH-TOKEN"
    };

    span.in_scope(|| {
        if let Some(refresh_token) = jar.get(cookie_name) {
            if let Ok(refresh_token) = b64.decode(refresh_token.value()) {
                if let Ok(access_token) = state
                    .auth
                    .create_access_token(&Bytes::copy_from_slice(&refresh_token[..]))
                {
                    return Ok((
                        access_token_cookie(
                            jar,
                            &access_token,
                            &state.auth.config,
                            state.secure_cookies,
                        ),
                        Redirect::to("/"),
                    ));
                }
            } else {
                return Err(Fail::Unauthorized("failed to decode refresh cookie"));
            }
        }

        Err(Fail::Unauthorized("no refresh token"))
    })
}
