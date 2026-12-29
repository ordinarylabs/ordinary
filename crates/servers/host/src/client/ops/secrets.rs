// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::client::OrdinaryHostClient;
use anyhow::bail;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Generate},
};
use hyper::header;
use ordinary_config::{OrdinaryAppConfig, OrdinaryHostConfig, SecretSource};
use ordinary_server_utils::X_CORRELATION_ID;
use x25519_dalek::{EphemeralSecret, PublicKey};

const ZEROED_KEY: [u8; 32] = [0u8; 32];

pub async fn host_store(
    host_client: &OrdinaryHostClient<'_>,
    proj_path: &str,
    name: &str,
    secret: &[u8],
) -> anyhow::Result<()> {
    let correlation_id = host_client
        .correlation_id
        .unwrap_or(uuid::Uuid::new_v4())
        .to_string();

    let config = OrdinaryHostConfig::get(proj_path, true)?;

    if let Some(secrets) = &config.secrets
        && let Some(secret_conf) = secrets.get(name)
        && let SecretSource::Stored = secret_conf.source
    {
        let access_token = host_client
            .host_get_access(None, Some(correlation_id.clone()))
            .await?;

        tracing::info!("getting public key...");

        let res = host_client
            .client
            .get(format!("{}/v1/keys/dh/public", host_client.addr))
            .header(X_CORRELATION_ID, correlation_id.as_str())
            .header(
                header::AUTHORIZATION,
                format!("Bearer {}", b64.encode(&access_token)),
            )
            .send()
            .await?;

        if !res.status().is_success() {
            bail!("failed to get public key. status: {}", res.status());
        }

        let public_key: [u8; 32] = res.bytes().await?.as_ref().try_into()?;

        tracing::info!("public key got.");

        if public_key == ZEROED_KEY {
            bail!("server public key should not be all zeroes");
        }

        let public_key = PublicKey::from(public_key);
        let ephemeral_secret = EphemeralSecret::random();
        let ephemeral_public_key = PublicKey::from(&ephemeral_secret);

        let shared_secret = ephemeral_secret.diffie_hellman(&public_key);

        if !shared_secret.was_contributory() {
            bail!("non-contributory shared secret");
        }

        let mut payload = ephemeral_public_key.as_bytes().to_vec();

        let cipher = XChaCha20Poly1305::new(shared_secret.as_bytes().into());
        let nonce = XNonce::generate();
        payload.extend_from_slice(nonce.as_slice());

        match cipher.encrypt(&nonce, secret) {
            Ok(encrypted) => {
                payload.extend_from_slice(&encrypted);
            }
            Err(err) => {
                bail!(err);
            }
        }

        tracing::info!("storing secret on API server...");
        let res = host_client
            .client
            .put(format!("{}/v1/secrets", host_client.addr))
            .body(payload)
            .query(&[("secret", name.to_string())])
            .header(X_CORRELATION_ID, correlation_id.as_str())
            .header(
                header::AUTHORIZATION,
                format!("Bearer {}", b64.encode(&access_token)),
            )
            .send()
            .await?;

        if !res.status().is_success() {
            bail!("failed to store secret. status: {}", res.status());
        }

        tracing::info!("secret stored.");
    } else {
        tracing::error!(file = %file!(), line = %line!(), "provided name not in secrets");
    }

    Ok(())
}

pub async fn app_store(
    host_client: &OrdinaryHostClient<'_>,
    proj_path: &str,
    name: &str,
    secret: &[u8],
) -> anyhow::Result<()> {
    let correlation_id = host_client
        .correlation_id
        .unwrap_or(uuid::Uuid::new_v4())
        .to_string();

    let host = host_client.host();
    let config = OrdinaryAppConfig::read_deploy(proj_path, Some(host))?;

    if let Some(secrets) = &config.secrets
        && let Some(secret_conf) = secrets.get(name)
        && let SecretSource::Stored = secret_conf.source
    {
        let access_token = host_client
            .host_get_access(None, Some(correlation_id.clone()))
            .await?;

        tracing::info!("getting public key...");

        let res = host_client
            .client
            .get(format!("{}/v1/app/keys/dh/public", host_client.addr))
            .query(&[("domain", config.domain(Some(host))?)])
            .header(X_CORRELATION_ID, correlation_id.as_str())
            .header(
                header::AUTHORIZATION,
                format!("Bearer {}", b64.encode(&access_token)),
            )
            .send()
            .await?;

        if !res.status().is_success() {
            bail!("failed to get public key. status: {}", res.status());
        }

        let public_key: [u8; 32] = res.bytes().await?.as_ref().try_into()?;

        tracing::info!("public key got.");

        if public_key == ZEROED_KEY {
            bail!("server public key should not be all zeroes");
        }

        let public_key = PublicKey::from(public_key);
        let ephemeral_secret = EphemeralSecret::random();
        let ephemeral_public_key = PublicKey::from(&ephemeral_secret);

        let shared_secret = ephemeral_secret.diffie_hellman(&public_key);

        if !shared_secret.was_contributory() {
            bail!("non-contributory shared secret");
        }

        let mut payload = ephemeral_public_key.as_bytes().to_vec();

        let cipher = XChaCha20Poly1305::new(shared_secret.as_bytes().into());
        let nonce = XNonce::generate();
        payload.extend_from_slice(nonce.as_slice());

        match cipher.encrypt(&nonce, secret) {
            Ok(encrypted) => {
                payload.extend_from_slice(&encrypted);
            }
            Err(err) => {
                bail!(err);
            }
        }

        tracing::info!("storing secret on API server...");
        let res = host_client
            .client
            .put(format!("{}/v1/app/secrets", host_client.addr))
            .body(payload)
            .query(&[
                ("domain", config.domain(Some(host))?),
                ("secret", name.to_string()),
            ])
            .header(X_CORRELATION_ID, correlation_id.as_str())
            .header(
                header::AUTHORIZATION,
                format!("Bearer {}", b64.encode(&access_token)),
            )
            .send()
            .await?;

        if !res.status().is_success() {
            bail!("failed to store secret. status: {}", res.status());
        }

        tracing::info!("secret stored.");
    } else {
        tracing::error!(file = %file!(), line = %line!(), "provided name not in secrets");
    }

    Ok(())
}
