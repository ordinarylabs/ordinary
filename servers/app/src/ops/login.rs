use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Form, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect};
use axum_extra::extract::CookieJar;
use axum_extra::extract::cookie::Cookie;
use cbwaw::AuthClient;
use serde::Deserialize;

use base64::{Engine, engine::general_purpose::STANDARD as b64};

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
    let password = login_form.password.as_bytes();
    let mfa_code = login_form.mfa_code;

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
                                    jar.add(
                                        Cookie::build(("token", b64.encode(token)))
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
