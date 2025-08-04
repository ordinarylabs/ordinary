use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Form, State};
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::response::IntoResponse;
use cbwaw::AuthClient;
use serde::Deserialize;
use sha2::{Digest, Sha256};

#[axum::debug_handler]
pub async fn start(
    State(state): State<Arc<crate::server::AppState>>,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("auth", flavor = "wasm");

    span.in_scope(|| match state.auth.registration_start(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            tracing::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    })
}

#[axum::debug_handler]
pub async fn finish(
    State(state): State<Arc<crate::server::AppState>>,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("auth", flavor = "wasm");

    span.in_scope(|| match state.auth.registration_finish(body) {
        Ok((v, account_bytes)) => {
            if let Ok(account) = std::str::from_utf8(&account_bytes) {
                let mut builder =
                    flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
                let mut vec_builder = builder.start_vector();
                vec_builder.push(account);

                // empty claims
                vec_builder.push(());

                vec_builder.end_vector();

                for action in &state.registration_actions {
                    if let Some(action) = state.actions.get(*action as usize) {
                        let span = tracing::info_span!("action");

                        span.in_scope(|| {
                            if let Err(err) = action.call(builder.view(), &state.actions) {
                                tracing::error!("{err}");
                            }
                        })
                    }
                }
            }

            (StatusCode::OK, v)
        }
        Err(e) => {
            tracing::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    })
}

#[derive(Deserialize, Debug)]
pub struct RegisterForm {
    account: String,
    password: String,
}

/// for <noscript> users
#[axum::debug_handler]
pub async fn form(
    State(state): State<Arc<crate::server::AppState>>,
    Form(register_form): Form<RegisterForm>,
) -> impl IntoResponse {
    let span = tracing::info_span!("auth", flavor = "noscript");

    span.in_scope(|| {
        let account = register_form.account.as_bytes();

        if account.len() > 255 {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                [(CONTENT_TYPE, "text/plain".to_string())],
                Bytes::copy_from_slice(b"encoded account cannot be more than 255 bytes!"),
            );
        }

        let password = register_form.password.as_bytes();

        let app_name = state.config.domain.as_bytes();

        let mut input = app_name.to_vec();
        input.extend_from_slice(account);
        input.extend_from_slice(password);

        // todo: make hash algo configurable
        let mut hasher = Sha256::new();

        hasher.update(&input);

        let password = &hasher.finalize()[..];

        match AuthClient::registration_start_req(account, password) {
            Ok((client_state, req)) => match state.auth.registration_start(req) {
                Ok(server_message) => match AuthClient::registration_finish_req(
                    account,
                    password,
                    &client_state,
                    &server_message[..],
                ) {
                    Ok((private_key, req)) => match state.auth.registration_finish(req) {
                        Ok((res, account_bytes)) => {
                            if let Ok(account) = std::str::from_utf8(&account_bytes) {
                                let mut builder = flexbuffers::Builder::new(
                                    flexbuffers::BuilderOptions::SHARE_NONE,
                                );
                                let mut vec_builder = builder.start_vector();
                                vec_builder.push(account);

                                // empty claims
                                vec_builder.push(());

                                vec_builder.end_vector();

                                for action in &state.registration_actions {
                                    if let Some(action) = state.actions.get(*action as usize) {
                                        let span = tracing::info_span!("action");

                                        span.in_scope(|| {
                                            if let Err(err) =
                                                action.call(builder.view(), &state.actions)
                                            {
                                                tracing::error!("{err}");
                                            }
                                        })
                                    }
                                }
                            }

                            match AuthClient::decrypt_totp_mfa_qr(
                                res,
                                private_key,
                                state.config.domain.clone(),
                                register_form.account,
                            ) {
                                Ok(qr_code) => {
                                    if let Some(idx) = state.mfa_totp_template_idx {
                                        if let Some(template) = state.templates.get(idx as usize) {
                                            match std::str::from_utf8(&account_bytes) {
                                                Ok(account) => {
                                                    match template.render(
                                                        "/totp".into(),
                                                        None,
                                                        None,
                                                        Some((
                                                            qr_code.clone(),
                                                            account.to_string(),
                                                        )),
                                                        &None,
                                                    ) {
                                                        Ok((mime, res)) => {
                                                            return (
                                                                StatusCode::OK,
                                                                [(CONTENT_TYPE, mime)],
                                                                res,
                                                            );
                                                        }
                                                        Err(err) => tracing::error!("{err}"),
                                                    }
                                                }
                                                Err(err) => tracing::error!("{err}"),
                                            }
                                        }
                                    }

                                    return (
                                        StatusCode::OK,
                                        [(CONTENT_TYPE, "text/html".to_string())],
                                        Bytes::copy_from_slice(qr_code.as_bytes()),
                                    );
                                }
                                Err(err) => tracing::error!("{err}"),
                            }
                        }
                        Err(err) => tracing::error!("{err}"),
                    },
                    Err(err) => tracing::error!("{err}"),
                },
                Err(err) => tracing::error!("{err}"),
            },
            Err(err) => tracing::error!("{err}"),
        }

        (
            StatusCode::INTERNAL_SERVER_ERROR,
            [(CONTENT_TYPE, "text/plain".to_string())],
            Bytes::copy_from_slice(b"error!"),
        )
    })
}

#[axum::debug_handler]
pub async fn hash_only(
    State(state): State<Arc<crate::server::AppState>>,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("auth", flavor = "js");

    span.in_scope(|| {
        if let Some(account_len) = body.get(0) {
            let account_len = *account_len as usize;

            if body.len() < account_len + 1 + 32 {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    [("content-type", "text/plain")],
                    String::from("error!"),
                );
            }

            let account_bytes = &body[1..account_len + 1];
            let password = &body[account_len + 1..];

            match AuthClient::registration_start_req(account_bytes, password) {
                Ok((client_state, req)) => match state.auth.registration_start(req) {
                    Ok(server_message) => match AuthClient::registration_finish_req(
                        account_bytes,
                        password,
                        &client_state,
                        &server_message[..],
                    ) {
                        Ok((private_key, req)) => match state.auth.registration_finish(req) {
                            Ok((res, account_bytes)) => {
                                if let Ok(account) = std::str::from_utf8(&account_bytes) {
                                    let mut builder = flexbuffers::Builder::new(
                                        flexbuffers::BuilderOptions::SHARE_NONE,
                                    );
                                    let mut vec_builder = builder.start_vector();
                                    vec_builder.push(account);

                                    // empty claims
                                    vec_builder.push(());

                                    vec_builder.end_vector();

                                    for action in &state.registration_actions {
                                        if let Some(action) = state.actions.get(*action as usize) {
                                            let span = tracing::info_span!("action");

                                            span.in_scope(|| {
                                                if let Err(err) =
                                                    action.call(builder.view(), &state.actions)
                                                {
                                                    tracing::error!("{err}");
                                                }
                                            })
                                        }
                                    }

                                    match AuthClient::decrypt_totp_mfa_qr(
                                        res,
                                        private_key,
                                        state.config.domain.clone(),
                                        account.into(),
                                    ) {
                                        Ok(qr_code) => {
                                            return (
                                                StatusCode::OK,
                                                [("content-type", "text/html")],
                                                qr_code,
                                            );
                                        }
                                        Err(err) => tracing::error!("{err}"),
                                    }
                                }
                            }
                            Err(err) => tracing::error!("{err}"),
                        },
                        Err(err) => tracing::error!("{err}"),
                    },
                    Err(err) => tracing::error!("{err}"),
                },
                Err(err) => tracing::error!("{err}"),
            }
        }

        (
            StatusCode::INTERNAL_SERVER_ERROR,
            [("content-type", "text/plain")],
            String::from("error!"),
        )
    })
}
