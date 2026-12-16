// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::OrdinaryHostServerState;
use crate::server::openapi::AUTH;
use crate::server::ops::accounts::invite_claims_validator;
use aes_gcm::aead::rand_core::{Rng, UnwrapErr};
use aes_gcm::aead::{Aead, Generate, KeyInit};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use anyhow::anyhow;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use getrandom::SysRng;
use ordinary_auth::{AuthClient, OrdinaryAccount, oidc};
use ordinary_config::{OidcProvider, OrdinaryHostConfig, SecretSource};
use ordinary_server_utils::{Fail, get_bearer_token_as_bytes};
use rand_chacha::rand_core::SeedableRng;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};
use tokio::sync::Mutex;
use tracing::instrument;
use url::Url;
use utoipa::ToSchema;
use uuid::Uuid;
use x25519_dalek::{EphemeralSecret, PublicKey};

struct OidcSession {
    provider: String,
    public_key: [u8; 32],
    csrf_token: oidc::CsrfToken,
    nonce: oidc::Nonce,
    pkce_verifier: oidc::PkceCodeVerifier,
}

// todo: current approach interrupts an active session upon restart;
// todo: if this map were to be persisted using LMDB a session could resume.
static OIDC_SESSIONS: LazyLock<Arc<Mutex<BTreeMap<Uuid, OidcSession>>>> =
    LazyLock::new(|| Arc::new(Mutex::new(BTreeMap::new())));

#[derive(Deserialize, ToSchema)]
pub struct StartRequest {
    /// name of the provider used for SSO
    provider: String,
    /// X25519 public key used to encrypt
    /// the refresh token upon response
    public_key: String,
}

#[derive(Serialize, ToSchema)]
pub struct StartResponse {
    /// UUID for the session that's been started.
    session_id: Uuid,
    /// URL that links to the provider's login page.
    auth_url: Url,
}

#[utoipa::path(
        post,
        path = "/accounts/oidc/start",
        tags = [AUTH],
        request_body(content = StartRequest, content_type = "application/json"),
        responses(
            (status = 200, description = "auth url", body = StartResponse),
        ),
)]
#[instrument(name = "auth" skip_all)]
pub async fn start(
    State(host_state): State<Arc<OrdinaryHostServerState>>,
    axum::extract::Json(StartRequest {
        provider,
        public_key,
    }): axum::extract::Json<StartRequest>,
) -> Result<impl IntoResponse, Fail> {
    let Ok(public_key) = b64.decode(public_key) else {
        return Err(Fail::BadRequest("failed to decode public key".into()));
    };
    let Ok(public_key): Result<[u8; 32], Vec<u8>> = public_key.try_into() else {
        return Err(Fail::BadRequest(
            "failed to convert public key to bytes".into(),
        ));
    };

    let config_reader = host_state.config.read().await;
    let (oidc_config, client_secret) = get_oidc_config(&host_state, &config_reader, &provider)?;

    let (auth_url, csrf_token, pkce_verifier, nonce) = oidc::connect_start(
        &host_state.oidc_http_client,
        oidc_config.issuer_url().clone(),
        oidc_config.client_id().clone(),
        client_secret,
        if oidc_config.use_port_for_redirect() {
            host_state.oidc_loopback_redirect_url.clone()
        } else {
            host_state.oidc_redirect_url.clone()
        },
    )
    .await?;

    drop(config_reader);

    let session_id = Uuid::now_v7();

    let mut sessions = OIDC_SESSIONS.lock().await;

    sessions.insert(
        session_id,
        OidcSession {
            provider,
            public_key,
            csrf_token,
            nonce,
            pkce_verifier,
        },
    );

    drop(sessions);

    Ok(axum::Json(StartResponse {
        session_id,
        auth_url,
    })
    .into_response())
}

#[derive(Deserialize, ToSchema)]
pub struct FinishRequest {
    /// ID of the session created in the start step.
    session_id: Uuid,
    /// Ed25519 public verifying key to be
    /// inserted in the refresh token's claims.
    verifying_key: String,

    state: String,
    code: String,

    account: String,
}

#[derive(Serialize, ToSchema)]
pub struct FinishResponse {
    public_key: String,
    iv: String,
    token: String,
}

#[utoipa::path(
        post,
        path = "/accounts/oidc/finish",
        tags = [AUTH],
        request_body(content = FinishRequest, content_type = "application/json"),
        responses(
            (status = 200, description = "confirmation", body = FinishResponse),
        ),
)]
#[expect(clippy::too_many_lines)]
#[instrument(name = "auth" skip_all)]
pub async fn finish(
    State(host_state): State<Arc<OrdinaryHostServerState>>,
    headers: HeaderMap,
    axum::extract::Json(FinishRequest {
        session_id,
        verifying_key,
        state,
        code,
        account,
    }): axum::extract::Json<FinishRequest>,
) -> Result<impl IntoResponse, Fail> {
    let Ok(verifying_key) = b64.decode(verifying_key) else {
        return Err(Fail::BadRequest("failed to decode verifying key".into()));
    };
    let Ok(verifying_key): Result<[u8; 32], Vec<u8>> = verifying_key.try_into() else {
        return Err(Fail::BadRequest(
            "failed to convert verifying key to bytes".into(),
        ));
    };

    let mut sessions = OIDC_SESSIONS.lock().await;

    let Some(session) = sessions.remove(&session_id) else {
        return Err(Fail::NotFound("session not found"));
    };

    drop(sessions);

    let config_reader = host_state.config.read().await;
    let (oidc_config, client_secret) =
        get_oidc_config(&host_state, &config_reader, &session.provider)?;

    let subject = oidc::connect_finish(
        &host_state.oidc_http_client,
        oidc_config.issuer_url().clone(),
        oidc_config.client_id().clone(),
        client_secret,
        if oidc_config.use_port_for_redirect() {
            host_state.oidc_loopback_redirect_url.clone()
        } else {
            host_state.oidc_redirect_url.clone()
        },
        code,
        state,
        session.csrf_token,
        session.pkce_verifier,
        session.nonce,
    )
    .await?;

    let oidc_account = OrdinaryAccount::Oidc(subject.as_str(), session.provider.as_str());
    let oidc_account_string = oidc_account.validate()?;

    let existing_account = host_state
        .auth
        .get_account_from_oidc(&oidc_account_string, &account)?;

    let account_id = if let Some(existing_account) = existing_account {
        existing_account.0
    } else {
        let account = OrdinaryAccount::Internal(&account);

        if host_state.auth.account_exists(&account)? {
            // todo: verify that a user can add this sign-in method to their account
            return Err(Fail::NotImplemented(
                "user currently has no way to add SSO to an existing account",
            ));

            // todo: store account name on the oidc_db
        }

        let Ok(invite_token) = get_bearer_token_as_bytes(&headers) else {
            return Err(Fail::Unauthorized("failed to get invite token as bytes"));
        };

        let checked_claims = host_state
            .auth
            .verify_invited_token(invite_token.as_ref())?;

        // todo: for accounts that register via OIDC there needs to be a way for them
        // todo: to set up the typical username/password/mfa flow, later.
        let mut placeholder_password = [0u8; 32];
        let mut rng =
            rand_chacha::ChaCha20Rng::try_from_rng(&mut SysRng).map_err(|err| anyhow!(err))?;

        rng.fill_bytes(&mut placeholder_password[..]);

        let password = b64.encode(&placeholder_password[..]);

        let (client_state, req) =
            AuthClient::registration_start_req(&account, password.as_bytes())?;

        let server_message = host_state.auth.registration_start(
            &req,
            None,
            Some(invite_claims_validator),
            Some(checked_claims),
        )?;

        let (_, req) = AuthClient::registration_finish_req(
            &account,
            &placeholder_password[..],
            client_state.as_ref(),
            server_message.as_ref(),
        )?;

        let (_, account_id, account_bytes, invite_claims) =
            host_state
                .auth
                .registration_finish(&req, None, Some(&oidc_account_string))?;

        if let Some(invite_claims) = invite_claims {
            host_state
                .set_claims(&account_bytes, invite_claims.as_ref())
                .await;
        }

        account_id
    };

    let refresh_token =
        host_state
            .auth
            .create_refresh_token(&account_id, &account, Some(&verifying_key))?;

    let public_key = PublicKey::from(session.public_key);

    let mut rng = UnwrapErr(SysRng);
    let ephemeral_secret = EphemeralSecret::random_from_rng(&mut rng);
    let ephemeral_public_key = PublicKey::from(&ephemeral_secret);

    let shared_secret = ephemeral_secret.diffie_hellman(&public_key);
    if !shared_secret.was_contributory() {
        return Err(Fail::BadRequest("non-contributory shared secret".into()));
    }

    let key =
        Key::<Aes256Gcm>::try_from(&shared_secret.as_bytes()[..]).map_err(|err| anyhow!(err))?;

    let cipher = Aes256Gcm::new(&key);
    let nonce = Nonce::generate(); // 96-bits; unique per message

    let ciphertext = cipher
        .encrypt(&nonce, refresh_token.as_ref())
        .map_err(|err| anyhow!(err))?;

    Ok(axum::Json(FinishResponse {
        iv: b64.encode(nonce),
        public_key: b64.encode(ephemeral_public_key),
        token: b64.encode(ciphertext),
    })
    .into_response())
}

/// `(oidc_config, client_secret)`
fn get_oidc_config<'a>(
    host_state: &Arc<OrdinaryHostServerState>,
    config_reader: &'a OrdinaryHostConfig,
    provider: &str,
) -> Result<(&'a OidcProvider, Option<String>), Fail> {
    let Some(oidc_config) = config_reader.oidc_provider(provider) else {
        return Err(Fail::NotFound("provider not found"));
    };

    if let Some(client_secret) = oidc_config.client_secret()
        && let Some(secrets) = &config_reader.secrets
        && let Some(ordinary_secret) = secrets.get(client_secret)
    {
        Ok((
            oidc_config,
            Some(match ordinary_secret.source {
                SecretSource::Env => std::env::var(client_secret).map_err(|err| anyhow!(err))?,
                SecretSource::Stored => {
                    let Some(secret_bytes) = host_state.storage.secrets.get(client_secret)? else {
                        return Err(Fail::InternalServerError("provider not configured"));
                    };

                    std::str::from_utf8(secret_bytes.as_ref())
                        .map_err(|err| anyhow!(err))?
                        .to_string()
                }
            }),
        ))
    } else {
        Ok((oidc_config, None))
    }
}
