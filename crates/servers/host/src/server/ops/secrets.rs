// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::openapi::APP;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use bytes::Bytes;
use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, KeyInit},
};
use ordinary_config::SecretSource;
use serde::Deserialize;
use std::sync::Arc;
use tracing::Instrument;
use utoipa::IntoParams;
use x25519_dalek::PublicKey;

#[derive(Deserialize, IntoParams)]
pub struct HostStoreParams {
    /// secret name
    #[serde(alias = "n", alias = "nm", alias = "name")]
    secret: String,
}

/// public key, nonce, MAC, at least one byte for secret
const MIN_BODY_LEN: usize = 32 + 24 + 16 + 1;
const ZEROED_KEY: [u8; 32] = [0u8; 32];

#[utoipa::path(
    put,
    path = "/app/secrets",
    tag = APP,
    request_body(content = [u8], content_type = "application/octet-stream"),
    params(HostStoreParams),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "update an application secret"),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn host_store(
    State(state): State<Arc<crate::server::OrdinaryHostServerState>>,
    Query(HostStoreParams { secret: n }): Query<HostStoreParams>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("host");
    let span = span.in_scope(|| tracing::info_span!("secrets"));
    let span = span.in_scope(|| tracing::info_span!("store"));

    async {
        if body.len() < MIN_BODY_LEN {
            tracing::error!(secret = %n, file = %file!(), line = %line!(),  "too small");
            return StatusCode::BAD_REQUEST.into_response();
        }

        let config = state.config.read().await;

        if let Ok(max_size) = usize::try_from(config.limits.storage.secrets.max_size)
            && body.len() > max_size + MIN_BODY_LEN - 1
        {
            tracing::error!(secret = %n, file = %file!(), line = %line!(),  "too big");
            return StatusCode::PAYLOAD_TOO_LARGE.into_response();
        }

        match crate::server::auth::check(&state, &headers, 0, "root") {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        let client_public_key: [u8; 32] = match (&body[0..32]).try_into() {
            Ok(v) => v,
            Err(err) => {
                tracing::error!(%err, file = %file!(), line = %line!());
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };

        if client_public_key == ZEROED_KEY {
            return StatusCode::BAD_REQUEST.into_response();
        }

        tracing::info!("storing");

        let read_config = state.config.read().await;

        if read_config.secrets.is_none() {
            tracing::error!(file = %file!(), line = %line!(), "no secrets configured for app");
            return (StatusCode::NOT_FOUND, "not found").into_response();
        }

        if let Some(secrets) = &read_config.secrets
            && let Some(secret) = secrets.get(&n)
            && let SecretSource::Stored = secret.source
        {
            let public_key = PublicKey::from(client_public_key);
            let shared_secret = state.dh_keypair.0.diffie_hellman(&public_key);

            let cipher = XChaCha20Poly1305::new(shared_secret.as_bytes().into());
            let Ok(nonce) = XNonce::try_from(&body[32..32 + 24]) else {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };

            let Ok(secret) = cipher.decrypt(&nonce, &body[32 + 24..]) else {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };

            if let Err(err) = state.storage.secrets.put(n.as_str(), &secret) {
                tracing::error!(%err, file = %file!(), line = %line!(), "failed to store secret");
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            } else {
                tracing::info!("stored secret");
                StatusCode::OK.into_response()
            }
        } else {
            tracing::error!(secret = %n, file = %file!(), line = %line!(),  "not found");
            (StatusCode::NOT_FOUND, "not found").into_response()
        }
    }
    .instrument(span)
    .await
}

#[derive(Deserialize, IntoParams)]
pub struct AppStoreParams {
    /// project domain
    #[serde(alias = "d")]
    domain: String,
    /// secret name
    #[serde(alias = "n", alias = "nm", alias = "name")]
    secret: String,
}

#[utoipa::path(
    put,
    path = "/app/secrets",
    tag = APP,
    request_body(content = [u8], content_type = "application/octet-stream"),
    params(AppStoreParams),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "update an application secret"),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn app_store(
    State(state): State<Arc<crate::server::OrdinaryHostServerState>>,
    Query(AppStoreParams { domain, secret }): Query<AppStoreParams>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("app", %domain);
    let span = span.in_scope(|| tracing::info_span!("secrets"));
    let span = span.in_scope(|| tracing::info_span!("store"));

    async {
        if body.len() < MIN_BODY_LEN {
            tracing::error!(%secret, file = %file!(), line = %line!(), "too small");
            return StatusCode::BAD_REQUEST.into_response();
        }

        let config = state.config.read().await;

        if let Ok(max_size) = usize::try_from(config.limits.storage.secrets.max_size)
            && body.len() > max_size + MIN_BODY_LEN - 1
        {
            tracing::error!(%secret, file = %file!(), line = %line!(), "too big");
            return StatusCode::PAYLOAD_TOO_LARGE.into_response();
        }

        let account = match crate::server::auth::check(&state, &headers, 0, &domain) {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        let client_public_key: [u8; 32] = match (&body[0..32]).try_into() {
            Ok(v) => v,
            Err(err) => {
                tracing::error!(%err, file = %file!(), line = %line!());
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };

        if client_public_key == ZEROED_KEY {
            return StatusCode::BAD_REQUEST.into_response();
        }

        tracing::info!(account, "storing");

        if let Some(wrapped_app) = state.servers.get_app_opt(&domain).await {
            if wrapped_app.inner.config.secrets.is_none() {
                tracing::error!(file = %file!(), line = %line!(), "no secrets configured for app");
                return (StatusCode::NOT_FOUND, "not found").into_response();
            }

            let name = secret.as_str();

            if let Some(secrets) = &wrapped_app.inner.config.secrets
                && let Some(secret) = secrets.get(name)
                && let SecretSource::Stored = secret.source
            {
                let public_key = PublicKey::from(client_public_key);
                let shared_secret = wrapped_app.dh_keypair.0.diffie_hellman(&public_key);

                let cipher = XChaCha20Poly1305::new(shared_secret.as_bytes().into());
                let Ok(nonce) = XNonce::try_from(&body[32..32 + 24]) else {
                    return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                };

                let Ok(secret) = cipher.decrypt(&nonce, &body[32 + 24..]) else {
                    return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                };

                if let Err(err) = wrapped_app.inner.put_secret(name, &secret) {
                    tracing::error!(%err, file = %file!(), line = %line!(), "failed to store secret");
                } else {
                    tracing::info!("stored secret");
                    return StatusCode::OK.into_response();
                }
            } else {
                tracing::error!(secret = %name, file = %file!(), line = %line!(), "not found");
                return (StatusCode::NOT_FOUND, "not found").into_response();
            }
        }

        StatusCode::INTERNAL_SERVER_ERROR.into_response()
    }
    .instrument(span)
    .await
}
