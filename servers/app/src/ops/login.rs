use std::sync::Arc;

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Form, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect};
use axum_extra::extract::CookieJar;
use axum_extra::extract::cookie::Cookie;
use cbwaw::AuthClient;
use serde::Deserialize;

use base64::{Engine, engine::general_purpose::STANDARD as b64};
use sha2::{Digest, Sha256};

#[axum::debug_handler]
pub async fn start(State(state): State<Arc<crate::AppState>>, body: Bytes) -> impl IntoResponse {
    match state.auth.login_start(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            println!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn finish(State(state): State<Arc<crate::AppState>>, body: Bytes) -> impl IntoResponse {
    match state.auth.login_finish(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            println!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[derive(Deserialize, Debug)]
pub struct LoginForm {
    username: String,
    password: String,
    mfa_code: String,
}

/// for <noscript> users
#[axum::debug_handler]
pub async fn form(
    State(state): State<Arc<crate::AppState>>,
    jar: CookieJar,
    Form(login_form): Form<LoginForm>,
) -> Result<(CookieJar, Redirect), StatusCode> {
    let username = login_form.username.as_bytes();

    if username.len() > 255 {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    }

    let password = login_form.password.as_bytes();
    let mfa_code = login_form.mfa_code;

    let app_name = state.config.domain.as_bytes();

    let mut input = app_name.to_vec();
    input.extend_from_slice(username);
    input.extend_from_slice(password);

    // todo: make hash algo configurable
    let mut hasher = Sha256::new();

    hasher.update(&input);

    let password = &hasher.finalize()[..];

    match AuthClient::login_start_req(username, password) {
        Ok((client_state, req)) => match state.auth.login_start(req) {
            Ok(server_message) => match AuthClient::login_finish_req(
                username,
                password,
                mfa_code,
                &client_state,
                &server_message[..],
            ) {
                Ok((req, session_key)) => match state.auth.login_finish(req) {
                    Ok(res) => {
                        match AuthClient::decrypt_token(res, &session_key) {
                            Ok(token) => {
                                return Ok((
                                    // todo: may also want to include an access token in the
                                    // todo: cookies. the refresh token will have a longer
                                    // todo: lifetime and will be checked on other routes if
                                    // todo: the access token is expired or not present.
                                    jar.add(
                                        Cookie::build(("refresh_token", b64.encode(token)))
                                            .secure(true)
                                            .http_only(true),
                                    ),
                                    // todo: need to configure this redirect
                                    Redirect::to("/"),
                                ));
                            }
                            Err(err) => println!("{err}"),
                        }
                    }
                    Err(err) => println!("{err}"),
                },
                Err(err) => println!("{err}"),
            },
            Err(err) => println!("{err}"),
        },
        Err(err) => println!("{err}"),
    }

    Err(StatusCode::INTERNAL_SERVER_ERROR)
}

#[axum::debug_handler]
pub async fn hash_only(
    State(state): State<Arc<crate::AppState>>,
    body: Bytes,
) -> impl IntoResponse {
    if let Some(username_len) = body.get(0) {
        if body.len() < (*username_len as usize) + 6 + 32 {
            return (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new());
        }

        let username = &body[1..*username_len as usize];
        let mfa_code = &body[*username_len as usize..*username_len as usize + 6];
        let password = &body[*username_len as usize + 6..];

        if let Ok(mfa_code) = std::str::from_utf8(mfa_code) {
            match AuthClient::login_start_req(username, password) {
                Ok((client_state, req)) => match state.auth.login_start(req) {
                    Ok(server_message) => match AuthClient::login_finish_req(
                        username,
                        password,
                        mfa_code.into(),
                        &client_state,
                        &server_message[..],
                    ) {
                        Ok((req, session_key)) => match state.auth.login_finish(req) {
                            Ok(res) => match AuthClient::decrypt_token(res, &session_key) {
                                Ok(token) => {
                                    return (StatusCode::OK, token);
                                }
                                Err(err) => println!("{err}"),
                            },
                            Err(err) => println!("{err}"),
                        },
                        Err(err) => println!("{err}"),
                    },
                    Err(err) => println!("{err}"),
                },
                Err(err) => println!("{err}"),
            }
        }
    }
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}
