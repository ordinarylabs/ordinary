// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use std::net::SocketAddr;
use std::sync::Arc;

use aes_gcm::{
    Aes256Gcm, Key, Nonce,
    aead::{Aead, Generate},
};
use axum::Extension;
use axum::body::Bytes;
use axum::extract::{ConnectInfo, Form, MatchedPath, Path, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::{Method, StatusCode, Uri};
use axum::response::IntoResponse;
use base64::{Engine as B64Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use bytes::{BufMut, BytesMut};
use getrandom::{SysRng, rand_core::UnwrapErr};
use hyper::HeaderMap;
use ordinary_auth::AuthClient;
use ordinary_config::ClientPasswordHash;
use ordinary_function::RenderMode;
use ordinary_server_utils::tcp::Sni;
use ordinary_server_utils::{get_bearer_token_as_bytes, get_host_fwd};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tower_http::request_id::RequestId;
use tracing::Instrument;
use x25519_dalek::{EphemeralSecret, PublicKey};

pub async fn start(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("auth", flv = %"wasm");

    span.in_scope(|| {
        let invite_token: Vec<u8>;

        let checked_claims = if state.auth.config.invite.is_some() {
            let Ok(token) = get_bearer_token_as_bytes(&headers) else {
                return StatusCode::UNAUTHORIZED.into_response();
            };

            invite_token = token;

            let Ok(checked_claims) = state.auth.verify_invited_token(invite_token.as_ref()) else {
                return StatusCode::UNAUTHORIZED.into_response();
            };

            Some(checked_claims)
        } else {
            None
        };

        match state
            .auth
            .registration_start(body, None, None, checked_claims)
        {
            Ok(v) => (StatusCode::OK, v).into_response(),
            Err(err) => {
                tracing::error!(%err);
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        }
    })
}

#[allow(clippy::too_many_arguments)]
pub async fn finish(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    addr: ConnectInfo<SocketAddr>,
    matched_path: MatchedPath,
    Path(path_params): Path<Vec<(String, String)>>,
    sni: Option<Extension<Sni>>,
    rid: Option<Extension<RequestId>>,
    headers: HeaderMap,
    method: Method,
    uri: Uri,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("auth", flv = %"wasm");

    async {
        let path = uri.path();
        let query = uri.query().map(ToString::to_string);

        let Some(host) = get_host_fwd(&headers, &uri, sni.map(|e| e.0).as_ref()) else {
            tracing::error!("no host");
            return StatusCode::BAD_REQUEST.into_response();
        };

        let Some(rid) = rid.and_then(|v| v.0.header_value().to_str().map(ToString::to_string).ok())
        else {
            tracing::error!("no rid");
            return StatusCode::BAD_REQUEST.into_response();
        };

        match state.auth.registration_finish(body, None) {
            Ok((v, account_bytes, _invite_claims)) => {
                if let Ok(account) = std::str::from_utf8(&account_bytes) {
                    let mut builder =
                        flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
                    let mut builder_vec = builder.start_vector();

                    let mut args_vec = builder_vec.start_vector();

                    args_vec.push(account);
                    args_vec.push(""); // empty qr code
                    let empty_recovery_codes = args_vec.start_vector();
                    empty_recovery_codes.end_vector();

                    args_vec.end_vector();
                    builder_vec.end_vector();

                    if let Some(function) = &state.registration_function {
                        let span = tracing::info_span!("fn", nm = %function.name);

                        async {
                            if let Err(err) = function
                                .call(
                                    Bytes::copy_from_slice(builder.view()),
                                    None,
                                    &addr.0.ip(),
                                    addr.port(),
                                    &host,
                                    &method,
                                    rid.as_str(),
                                    &headers,
                                    path,
                                    matched_path.as_str(),
                                    path_params.clone(),
                                    query.as_deref(),
                                )
                                .await
                            {
                                tracing::error!(%err);
                            }
                        }
                        .instrument(span)
                        .await;
                    }
                }

                (StatusCode::OK, v).into_response()
            }
            Err(err) => {
                tracing::error!(%err);
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        }
    }
    .instrument(span)
    .await
}

#[derive(Deserialize, Debug)]
pub struct RegisterForm {
    account: String,
    password: String,
    invite_token: Option<String>,
}

#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
/// for <noscript> users
pub async fn form(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    addr: ConnectInfo<SocketAddr>,
    matched_path: MatchedPath,
    Path(path_params): Path<Vec<(String, String)>>,
    sni: Option<Extension<Sni>>,
    rid: Option<Extension<RequestId>>,
    headers: HeaderMap,
    method: Method,
    uri: Uri,
    Form(register_form): Form<RegisterForm>,
) -> impl IntoResponse {
    let span = tracing::info_span!("auth", flv = %"noscript");

    async {
        let path = uri.path();
        let query = uri.query().map(ToString::to_string);

        let Some(host) = get_host_fwd(&headers, &uri, sni.map(|e| e.0).as_ref()) else {
            tracing::error!("no host");
            return StatusCode::BAD_REQUEST.into_response();
        };

        let Some(rid) = rid
            .map(|e| e.0)
            .and_then(|v| v.header_value().to_str().map(ToString::to_string).ok())
        else {
            tracing::error!("no rid");
            return StatusCode::BAD_REQUEST.into_response();
        };

        let account = register_form.account.as_bytes();

        if account.len() > 255 {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                [(CONTENT_TYPE, "text/plain".to_string())],
                Bytes::copy_from_slice(b"encoded account cannot be more than 255 bytes!"),
            )
                .into_response();
        }

        let password = register_form.password.as_bytes();
        let app_name = state.domain.as_bytes();

        let mut input = app_name.to_vec();
        input.extend_from_slice(account);
        input.extend_from_slice(password);

        let mut password = vec![];

        if let Some(auth) = &state.config.auth {
            match &auth.client_hash {
                ClientPasswordHash::Sha256 => {
                    let mut hasher = Sha256::new();
                    hasher.update(&input);
                    password = hasher.finalize().to_vec();
                }
            }
        }

        let invite_token: Vec<u8>;

        let checked_claims = if state.auth.config.invite.is_some()
            && let Some(token) = register_form.invite_token
        {
            match b64.decode(token) {
                Ok(token) => {
                    invite_token = token;

                    let Ok(checked_claims) = state.auth.verify_invited_token(invite_token.as_ref())
                    else {
                        return StatusCode::UNAUTHORIZED.into_response();
                    };

                    Some(checked_claims)
                }
                Err(err) => {
                    tracing::error!(%err);
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        [(CONTENT_TYPE, "text/plain".to_string())],
                        Bytes::copy_from_slice(b"error!"),
                    )
                        .into_response();
                }
            }
        } else {
            None
        };

        match AuthClient::registration_start_req(account, &password[..]) {
            Ok((client_state, req)) => {
                match state
                    .auth
                    .registration_start(req, None, None, checked_claims)
                {
                    Ok(server_message) => match AuthClient::registration_finish_req(
                        account,
                        &password[..],
                        &client_state,
                        &server_message[..],
                    ) {
                        Ok((private_key, req)) => match state.auth.registration_finish(req, None) {
                            Ok((res, account_bytes, _invite_claims)) => {
                                if let Ok(account) = std::str::from_utf8(&account_bytes) {
                                    let mut builder = flexbuffers::Builder::new(
                                        &flexbuffers::BuilderOptions::SHARE_NONE,
                                    );
                                    let mut builder_vec = builder.start_vector();

                                    let mut args_vec = builder_vec.start_vector();
                                    args_vec.push(account);

                                    match AuthClient::decrypt_totp_mfa_to_qr_svg(
                                        &res,
                                        private_key,
                                        state.domain.clone(),
                                        register_form.account,
                                    ) {
                                        Ok((qr_code, recovery_codes)) => {
                                            args_vec.push(qr_code.as_str());

                                            let mut recovery_codes_vec = args_vec.start_vector();

                                            let mut recovery_code = String::new();

                                            for (i, c) in recovery_codes.chars().enumerate() {
                                                if i != 0 && i % 11 == 0 {
                                                    recovery_codes_vec.push(recovery_code.as_str());
                                                    recovery_code.clear();
                                                } else {
                                                    recovery_code.push(c);
                                                }
                                            }

                                            recovery_codes_vec.end_vector();
                                        }
                                        Err(err) => {
                                            tracing::error!(%err);
                                            return (
                                                StatusCode::INTERNAL_SERVER_ERROR,
                                                [(CONTENT_TYPE, "text/plain".to_string())],
                                                Bytes::copy_from_slice(b"error!"),
                                            )
                                                .into_response();
                                        }
                                    }

                                    args_vec.end_vector();
                                    builder_vec.end_vector();

                                    if let Some(function) = &state.registration_function {
                                        let span = tracing::info_span!("fn", nm = %function.name);

                                        async {
                                            let (res, code, _metadata) = match function
                                                .render(
                                                    Bytes::copy_from_slice(builder.view()),
                                                    RenderMode::Input(None),
                                                    &addr.0.ip(),
                                                    addr.port(),
                                                    &host,
                                                    &method,
                                                    rid.as_str(),
                                                    &headers,
                                                    path,
                                                    matched_path.as_str(),
                                                    path_params,
                                                    query.as_deref(),
                                                )
                                                .await
                                            {
                                                Ok(res) => res,
                                                Err(err) => {
                                                    tracing::error!(%err);
                                                    return StatusCode::INTERNAL_SERVER_ERROR
                                                        .into_response();
                                                }
                                            };

                                            match StatusCode::from_u16(code) {
                                                Ok(status_code) => {
                                                    (status_code, res).into_response()
                                                }
                                                Err(err) => {
                                                    tracing::error!(%err);
                                                    StatusCode::INTERNAL_SERVER_ERROR
                                                        .into_response()
                                                }
                                            }
                                        }
                                        .instrument(span)
                                        .await;
                                    }
                                }
                            }
                            Err(err) => tracing::error!(%err),
                        },
                        Err(err) => tracing::error!(%err),
                    },
                    Err(err) => tracing::error!(%err),
                }
            }
            Err(err) => tracing::error!(%err),
        }

        (
            StatusCode::INTERNAL_SERVER_ERROR,
            [(CONTENT_TYPE, "text/plain".to_string())],
            Bytes::copy_from_slice(b"error!"),
        )
            .into_response()
    }
    .instrument(span)
    .await
}

const ZEROED_KEY: [u8; 32] = [0u8; 32];

#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
pub async fn hash_only(
    State(state): State<Arc<crate::server::OrdinaryAppServerState>>,
    addr: ConnectInfo<SocketAddr>,
    matched_path: MatchedPath,
    Path(path_params): Path<Vec<(String, String)>>,
    sni: Option<Extension<Sni>>,
    rid: Option<Extension<RequestId>>,
    headers: HeaderMap,
    method: Method,
    uri: Uri,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("auth", flv = %"js");

    async {
        let path = uri.path();
        let query = uri.query().map(ToString::to_string);

        let Some(host) = get_host_fwd(&headers, &uri, sni.map(|e| e.0).as_ref()) else {
            tracing::error!("no host");
            return StatusCode::BAD_REQUEST.into_response();
        };

        let Some(rid) = rid.and_then(|v| v.0.header_value().to_str().map(ToString::to_string).ok())
        else {
            tracing::error!("no rid");
            return StatusCode::BAD_REQUEST.into_response();
        };

        let invite_token: Vec<u8>;

        let checked_claims = if state.auth.config.invite.is_some() {
            let Ok(token) = get_bearer_token_as_bytes(&headers) else {
                return StatusCode::UNAUTHORIZED.into_response();
            };

            invite_token = token;

            let Ok(checked_claims) = state.auth.verify_invited_token(invite_token.as_ref()) else {
                return StatusCode::UNAUTHORIZED.into_response();
            };

            Some(checked_claims)
        } else {
            None
        };

        if let Some(account_len) = body.first() {
            let account_len = *account_len as usize;

            if body.len() < account_len + 1 + 32 + 32 {
                return StatusCode::BAD_REQUEST.into_response();
            }

            let account_bytes = &body[1..=account_len];
            let password = &body[account_len + 1..account_len + 1 + 32];
            let public_key: [u8; 32] =
                match body[account_len + 1 + 32..account_len + 1 + 32 + 32].try_into() {
                    Ok(pk) => {
                        if pk == ZEROED_KEY {
                            tracing::error!("public key cannot be all 0s");
                            return StatusCode::BAD_REQUEST.into_response();
                        }

                        pk
                    }
                    Err(err) => {
                        tracing::error!(%err);
                        return StatusCode::EXPECTATION_FAILED.into_response();
                    }
                };

            match AuthClient::registration_start_req(account_bytes, password) {
                Ok((client_state, req)) => {
                    match state
                        .auth
                        .registration_start(req, None, None, checked_claims)
                    {
                        Ok(server_message) => match AuthClient::registration_finish_req(
                            account_bytes,
                            password,
                            &client_state,
                            &server_message[..],
                        ) {
                            Ok((private_key, req)) => {
                                match state.auth.registration_finish(req, None) {
                                    Ok((res, account_bytes, _invite_claims)) => {
                                        if let Ok(account) = std::str::from_utf8(&account_bytes) {
                                            let mut builder = flexbuffers::Builder::new(
                                                &flexbuffers::BuilderOptions::SHARE_NONE,
                                            );
                                            let mut builder_vec = builder.start_vector();

                                            let mut args_vec = builder_vec.start_vector();

                                            args_vec.push(account);
                                            args_vec.push(""); // empty qr code
                                            let empty_recovery_codes = args_vec.start_vector();
                                            empty_recovery_codes.end_vector();

                                            args_vec.end_vector();
                                            builder_vec.end_vector();

                                            if let Some(function) = &state.registration_function {
                                                let span = tracing::info_span!("fn", nm = %function.name);

                                                async {
                                                    if let Err(err) = function
                                                        .call(
                                                            Bytes::copy_from_slice(builder.view()),
                                                            None,
                                                            &addr.0.ip(),
                                                            addr.port(),
                                                            &host,
                                                            &method,
                                                            rid.as_str(),
                                                            &headers,
                                                            path,
                                                            matched_path.as_str(),
                                                            path_params.clone(),
                                                            query.as_deref(),
                                                        ).await
                                                    {
                                                        tracing::error!(%err);
                                                    }
                                                }.instrument(span).await;
                                            }

                                            match AuthClient::decrypt_totp_mfa_to_qr_svg(
                                                &res,
                                                private_key,
                                                state.domain.clone(),
                                                account.into(),
                                            ) {
                                                Ok((qr_code, recovery_codes)) => {
                                                    use aes_gcm::aead::KeyInit;

                                                    let public_key = PublicKey::from(public_key);
                                                    let mut rng = UnwrapErr(SysRng);
                                                    let ephemeral_secret =
                                                        EphemeralSecret::random_from_rng(&mut rng);
                                                    let ephemeral_public_key =
                                                        PublicKey::from(&ephemeral_secret);

                                                    let shared_secret = ephemeral_secret
                                                        .diffie_hellman(&public_key);
                                                    if !shared_secret.was_contributory() {
                                                        tracing::error!(
                                                        "non-contributory shared secret"
                                                    );
                                                        return StatusCode::BAD_REQUEST
                                                            .into_response();
                                                    }

                                                    if let Ok(key) = Key::<Aes256Gcm>::try_from(
                                                        &shared_secret.as_bytes()[..],
                                                    ) {
                                                        let cipher = Aes256Gcm::new(&key);
                                                        let nonce = Nonce::generate(); // 96-bits; unique per message

                                                        let ciphertext = match cipher.encrypt(
                                                            &nonce,
                                                            format!("{recovery_codes}__{qr_code}")
                                                                .as_ref(),
                                                        ) {
                                                            Ok(v) => v,
                                                            Err(err) => {
                                                                tracing::error!(%err);
                                                                return StatusCode::INTERNAL_SERVER_ERROR
                                                                    .into_response();
                                                            }
                                                        };

                                                        let mut res = BytesMut::new();

                                                        res.put(&ephemeral_public_key.as_bytes()[..]);
                                                        res.put(&nonce[..]);
                                                        res.put(&ciphertext[..]);

                                                        return (StatusCode::OK, res).into_response();
                                                    }
                                                }
                                                Err(err) => tracing::error!(%err),
                                            }
                                        }
                                    }
                                    Err(err) => tracing::error!(%err),
                                }
                            }
                            Err(err) => tracing::error!(%err),
                        },
                        Err(err) => tracing::error!(%err),
                    }
                }
                Err(err) => tracing::error!(%err),
            }
        }

        StatusCode::INTERNAL_SERVER_ERROR.into_response()
    }.instrument(span).await
}
