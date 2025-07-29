use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect};
use axum_extra::extract::CookieJar;
use axum_extra::extract::cookie::{Cookie, SameSite};
use cookie::time::Duration;

use base64::{Engine as B64Engine, engine::general_purpose::STANDARD as b64};
use configinator::AuthConfig;

// ?? evaluate creating read-only tokens to be used for templates ('__Host-' sent on every
// ?? request), and action tokens ('__Secure-' to be sent for only specific paths corresponding
// ?? to actions).
fn access_token_cookie(
    jar: CookieJar,
    token: &Bytes,
    auth_config: &AuthConfig,
    secure: bool,
) -> CookieJar {
    let name = if secure {
        "__Host-ORDINARY-ACCESS-TOKEN"
    } else {
        "ORDINARY-ACCESS-TOKEN"
    };

    jar.add(
        Cookie::build((name, b64.encode(token)))
            .secure(secure)
            .http_only(true)
            .path("/")
            .same_site(SameSite::Strict)
            .max_age(Duration::seconds(auth_config.access_token.lifetime as i64)),
    )
}

#[axum::debug_handler]
pub async fn access_get(
    State(state): State<Arc<crate::AppState>>,
    jar: CookieJar,
    body: Bytes,
) -> impl IntoResponse {
    match state.auth.access_get(body) {
        Ok(token) => {
            let cookie = if state.auth.config.cookies_enabled {
                Some(access_token_cookie(
                    jar,
                    &token,
                    &state.auth.config,
                    // todo: cookie "secure" should be distinct from TLS "secure"
                    // ?? there are situations where the cooke should be secure
                    // ?? despite not terminating TLS at the port this service exposes
                    // ?? (e.g when running behind a reverse proxy or CDN that handles TLS)
                    state.secure,
                ))
            } else {
                None
            };

            (StatusCode::OK, cookie, token)
        }
        Err(e) => {
            tracing::warn!("{e}");
            (StatusCode::UNAUTHORIZED, None, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn access(
    State(state): State<Arc<crate::AppState>>,
    jar: CookieJar,
) -> Result<(CookieJar, Redirect), StatusCode> {
    if let Some(refresh_token) = jar.get("__Secure-ORDINARY-REFRESH-TOKEN") {
        if let Ok(refresh_token) = b64.decode(refresh_token.value()) {
            if let Ok(access_token) = state
                .auth
                .access_get(Bytes::copy_from_slice(&refresh_token[..]))
            {
                return Ok((
                    access_token_cookie(jar, &access_token, &state.auth.config, state.secure),
                    Redirect::to("/"),
                ));
            }
        }
    }

    return Err(StatusCode::UNAUTHORIZED);
}
