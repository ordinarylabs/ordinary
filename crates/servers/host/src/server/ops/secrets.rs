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
use ordinary_server_utils::Fail;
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
    Query(HostStoreParams { secret }): Query<HostStoreParams>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("host");
    let span = span.in_scope(|| tracing::info_span!("secrets"));
    let span = span.in_scope(|| tracing::info_span!("store"));

    async {
        if body.len() < MIN_BODY_LEN {
            return Err(Fail::BadRequest("too small".into()));
        }

        let config = state.config.read().await;

        if let Ok(max_size) = usize::try_from(config.limits.storage.secrets.max_size)
            && body.len() > max_size + MIN_BODY_LEN - 1
        {
            return Err(Fail::PayloadTooLarge("too big"));
        }

        crate::server::auth::check(&state, &headers, 0, "root")?;

        let Ok(client_public_key): Result<[u8; 32], _> = (&body[0..32]).try_into() else {
            return Err(Fail::InternalServerError(
                "client public key is not 32 bytes",
            ));
        };

        if client_public_key == ZEROED_KEY {
            return Err(Fail::BadRequest("public key cannot be all 0s".into()));
        }

        tracing::info!("storing...");

        let read_config = state.config.read().await;

        if read_config.secrets.is_none() {
            return Err(Fail::NotFound("no secrets configured for host"));
        }

        let name = secret.as_str();

        if let Some(secrets) = &read_config.secrets
            && let Some(secret) = secrets.get(name)
            && let SecretSource::Stored = secret.source
        {
            let public_key = PublicKey::from(client_public_key);
            let shared_secret = state.dh_keypair.0.diffie_hellman(&public_key);

            let cipher = XChaCha20Poly1305::new(shared_secret.as_bytes().into());
            let Ok(nonce) = XNonce::try_from(&body[32..32 + 24]) else {
                return Err(Fail::InternalServerError("failed to parse xnonce"));
            };

            let Ok(secret) = cipher.decrypt(&nonce, &body[32 + 24..]) else {
                return Err(Fail::InternalServerError("failed to decrypt secret"));
            };

            state.storage.secrets.put(name, &secret)?;
            tracing::info!("stored secret");

            Ok(StatusCode::OK.into_response())
        } else {
            Err(Fail::NotFound("secret not found"))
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
) -> Result<impl IntoResponse, Fail> {
    let span = tracing::info_span!("app", %domain);
    let span = span.in_scope(|| tracing::info_span!("secrets"));
    let span = span.in_scope(|| tracing::info_span!("store"));

    async {
        if body.len() < MIN_BODY_LEN {
            return Err(Fail::BadRequest("too small".into()));
        }

        let config = state.config.read().await;

        if let Ok(max_size) = usize::try_from(config.limits.storage.secrets.max_size)
            && body.len() > max_size + MIN_BODY_LEN - 1
        {
            return Err(Fail::PayloadTooLarge("too big"));
        }

        let account = crate::server::auth::check(&state, &headers, 0, &domain)?;

        let Ok(client_public_key): Result<[u8; 32], _> = (&body[0..32]).try_into() else {
            return Err(Fail::InternalServerError(
                "client public key is not 32 bytes",
            ));
        };

        if client_public_key == ZEROED_KEY {
            return Err(Fail::BadRequest("public key cannot be all 0s".into()));
        }

        tracing::info!(account, "storing...");

        let wrapped_app = state.servers.get_app(&domain).await?;

        if wrapped_app.inner.config.secrets.is_none() {
            return Err(Fail::NotFound("no secrets configured for app"));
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
                return Err(Fail::InternalServerError("failed to parse xnonce"));
            };

            let Ok(secret) = cipher.decrypt(&nonce, &body[32 + 24..]) else {
                return Err(Fail::InternalServerError("failed to decrypt secret"));
            };

            wrapped_app.inner.put_secret(name, &secret)?;
            tracing::info!("stored secret");

            Ok(StatusCode::OK.into_response())
        } else {
            Err(Fail::NotFound("secret not found"))
        }
    }
    .instrument(span)
    .await
}
