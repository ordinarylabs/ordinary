// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::api_account_claims;
use crate::client::{OrdinaryApiClient, compress_zstd, get_client_dir, strip_http};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use bytes::{Bytes, BytesMut};
use ed25519_dalek::SigningKey;
use ordinary_auth::token::check_exp;
use ordinary_auth::{AuthClient, OsRng};
use ordinary_config::OrdinaryConfig;
use ordinary_types::flexbuffer_reader_to_json;
use serde_json::Value;
use std::error::Error;
use std::fs::read_to_string;
use std::path::Path;
use totp_rs::TOTP;

pub async fn register(
    api_client: &OrdinaryApiClient<'_>,
    password: &str,
    invite_code: &&str,
) -> Result<(TOTP, String), Box<dyn Error>> {
    let (password, domain) = api_client.get_password_hash_and_domain(password);

    let decoded_invite_token = Bytes::copy_from_slice(&b64.decode(invite_code)?[..]);

    let (state, registration_start_req) = AuthClient::registration_start_req(
        api_client.account.as_bytes(),
        &password,
        Some(decoded_invite_token),
    )?;

    tracing::info!("registration starting...");
    let res = api_client
        .client
        .put(format!(
            "{}/v1/accounts/registration/start",
            api_client.addr
        ))
        .body(compress_zstd(&registration_start_req[..])?)
        .header("Content-Encoding", "zstd")
        .send()
        .await?;

    if !res.status().is_success() {
        return Err("failed 'registration' request".into());
    }

    let registration_start_res = res.bytes().await?;

    let (private_key, registration_finish_req) = AuthClient::registration_finish_req(
        api_client.account.as_bytes(),
        &password,
        &state,
        &registration_start_res,
    )?;

    tracing::info!("finishing registration...");
    let res = api_client
        .client
        .put(format!(
            "{}/v1/accounts/registration/finish",
            api_client.addr
        ))
        .body(compress_zstd(&registration_finish_req[..])?)
        .header("Content-Encoding", "zstd")
        .send()
        .await?;

    if !res.status().is_success() {
        return Err("failed 'registration' request".into());
    }

    let registration_finish_res = res.bytes().await?;

    tracing::info!("registration finished.");

    let (totp, recovery_codes_str) = AuthClient::decrypt_totp_mfa(
        &registration_finish_res,
        private_key,
        domain.into(),
        api_client.account.into(),
    )?;

    Ok((totp, recovery_codes_str))
}

pub async fn login(
    api_client: &OrdinaryApiClient<'_>,
    password: &str,
    mfa_code: &str,
) -> Result<(), Box<dyn Error>> {
    let (password, _) = api_client.get_password_hash_and_domain(password);
    let (mfa_code, domain) = api_client.get_password_hash_and_domain(mfa_code);

    let signing_key: SigningKey = SigningKey::generate(&mut OsRng);
    let verifying_key = signing_key.verifying_key();

    let (state, login_start_req) =
        AuthClient::login_start_req(api_client.account.as_bytes(), &password)?;

    tracing::info!("login starting...");
    let res = api_client
        .client
        .put(format!("{}/v1/accounts/login/start", api_client.addr))
        .body(compress_zstd(&login_start_req[..])?)
        .header("Content-Encoding", "zstd")
        .send()
        .await?;

    if !res.status().is_success() {
        return Err("failed 'login' request".into());
    }

    let login_start_res = res.bytes().await?;

    let (login_finish_req, session_key) = AuthClient::login_finish_req(
        api_client.account.as_bytes(),
        &password,
        &mfa_code,
        &state,
        &login_start_res,
        Some(verifying_key.as_bytes()),
    )?;

    tracing::info!("finishing login...");
    let res = api_client
        .client
        .put(format!("{}/v1/accounts/login/finish", api_client.addr))
        .body(compress_zstd(&login_finish_req[..])?)
        .header("Content-Encoding", "zstd")
        .send()
        .await?;

    if !res.status().is_success() {
        return Err("failed 'login' request".into());
    }

    let login_finish_res = res.bytes().await?;

    tracing::info!("login finished.");
    let refresh_token = AuthClient::decrypt_token(&login_finish_res, &session_key)?;

    tracing::info!("writing refresh token to ./.ordinary/clients...");

    let client_dir = get_client_dir(domain, api_client.account);
    std::fs::create_dir_all(&client_dir)?;

    std::fs::write(client_dir.join("refresh_token"), refresh_token)?;
    std::fs::write(client_dir.join("signing_key"), signing_key.as_bytes())?;

    let access_token_path = client_dir.join("access_token");

    if std::fs::read(&access_token_path).is_ok() {
        std::fs::remove_file(access_token_path)?;
    }

    api_client.get_access(None).await?;

    tracing::info!("logged in.");

    Ok(())
}

pub async fn get_access(
    api_client: &OrdinaryApiClient<'_>,
    duration_s: Option<u32>,
) -> Result<Vec<u8>, Box<dyn Error>> {
    tracing::info!("checking for access token...");

    let domain = match api_client.api_domain {
        Some(domain) => domain,
        None => strip_http(api_client.addr),
    };

    let client_dir = get_client_dir(domain, api_client.account);

    let access_token = std::fs::read(client_dir.join("access_token"));

    let need_new_token = if let Ok(access_token) = &access_token {
        if access_token.len() < 4 {
            tracing::warn!("access token doesn't have expiration; fetching...");
            true
        } else if !check_exp(access_token)? {
            tracing::warn!("access token expired; refetching...");
            true
        } else {
            false
        }
    } else {
        tracing::warn!("access token not present; fetching...");
        true
    };

    let mut access_token: BytesMut = if need_new_token {
        let mut refresh_token: BytesMut =
            Bytes::copy_from_slice(&std::fs::read(client_dir.join("refresh_token"))?[..]).into();

        if !check_exp(&refresh_token[..])? {
            return Err("expired refresh token. login again".into());
        }

        OrdinaryApiClient::sign_token(&client_dir, &mut refresh_token, None, None)?;

        let req = AuthClient::access_get_req(&refresh_token);

        let res = api_client
            .client
            .put(format!("{}/v1/accounts/access/get", api_client.addr))
            .body(compress_zstd(&req[..])?)
            .header("Content-Encoding", "zstd")
            .send()
            .await?;

        if !res.status().is_success() {
            return Err("failed 'access' request".into());
        }

        let access_token = res.bytes().await?;

        tracing::info!("writing access token to ./.ordinary/clients...");
        std::fs::write(client_dir.join("access_token"), &access_token)?;

        tracing::info!("access granted.");
        access_token
    } else {
        tracing::info!("access granted.");
        let token = access_token?;
        Bytes::copy_from_slice(&token[..])
    }
    .into();

    OrdinaryApiClient::sign_token(&client_dir, &mut access_token, None, duration_s)?;

    Ok(access_token.into())
}

pub async fn reset_password(
    api_client: &OrdinaryApiClient<'_>,
    old_password: &str,
    mfa_code: &str,
    new_password: &str,
) -> Result<(), Box<dyn Error>> {
    let (old_password, domain) = api_client.get_password_hash_and_domain(old_password);
    let (mfa_code, _) = api_client.get_password_hash_and_domain(mfa_code);

    tracing::info!("resetting password...");

    let (state, login_start_req) =
        AuthClient::reset_password_login_start_req(api_client.account.as_bytes(), &old_password)?;

    tracing::info!("reset login starting...");
    let login_start_res = api_client
        .client
        .put(format!(
            "{}/v1/accounts/password/reset/login/start",
            api_client.addr
        ))
        .body(compress_zstd(&login_start_req[..])?)
        .header("Content-Encoding", "zstd")
        .send()
        .await?
        .bytes()
        .await?;

    let signing_key: SigningKey = SigningKey::generate(&mut OsRng);
    let verifying_key = signing_key.verifying_key();

    let (login_finish_req, session_key) = AuthClient::reset_password_login_finish_req(
        api_client.account.as_bytes(),
        &old_password,
        &mfa_code,
        &state,
        &login_start_res,
        Some(verifying_key.as_bytes()),
    )?;

    tracing::info!("finishing reset login...");
    let login_finish_res = api_client
        .client
        .put(format!(
            "{}/v1/accounts/password/reset/login/finish",
            api_client.addr
        ))
        .body(compress_zstd(&login_finish_req[..])?)
        .header("Content-Encoding", "zstd")
        .send()
        .await?
        .bytes()
        .await?;

    tracing::info!("reset login finished.");
    let mut reset_token: BytesMut =
        AuthClient::decrypt_token(&login_finish_res, &session_key)?.into();

    let client_dir = get_client_dir(domain, api_client.account);

    OrdinaryApiClient::sign_token(&client_dir, &mut reset_token, Some(signing_key), None)?;

    let (new_password, _) = api_client.get_password_hash_and_domain(new_password);

    let (state, registration_start_req) = AuthClient::password_reset_registration_start_req(
        api_client.account.as_bytes(),
        &new_password,
    )?;

    tracing::info!("reset re-registration starting...");
    let registration_start_res = api_client
        .client
        .put(format!(
            "{}/v1/accounts/password/reset/registration/start",
            api_client.addr
        ))
        .body(compress_zstd(&registration_start_req[..])?)
        .header("Content-Encoding", "zstd")
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(&reset_token[..])),
        )
        .send()
        .await?
        .bytes()
        .await?;

    let registration_finish_req = AuthClient::password_reset_registration_finish_req(
        api_client.account.as_bytes(),
        &new_password,
        &state,
        &registration_start_res,
    )?;

    tracing::info!("finishing reset re-registration...");
    api_client
        .client
        .put(format!(
            "{}/v1/accounts/password/reset/registration/finish",
            api_client.addr
        ))
        .body(compress_zstd(&registration_finish_req[..])?)
        .header("Content-Encoding", "zstd")
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(&reset_token[..])),
        )
        .send()
        .await?
        .bytes()
        .await?;

    tracing::info!("reset re-registration finished.");

    Ok(())
}

// todo: /accounts/password/forgot/
// todo: /accounts/mfa/totp/reset/
// todo: /accounts/mfa/totp/lost/
// todo: /accounts/delete/
// todo: /accounts/recovery-codes/reset/

pub async fn invite_account(
    api_client: &OrdinaryApiClient<'_>,
    app_domain: &str,
    account_name: &str,
    permissions: Vec<u8>,
) -> Result<String, Box<dyn Error>> {
    let access_token = api_client.get_access(None).await?;

    tracing::info!("inviting API account...");

    let mut builder = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
    let mut builder_vec = builder.start_vector();

    builder_vec.push(account_name);
    let mut permissions_vec = builder_vec.start_vector();

    for perm in permissions {
        permissions_vec.push(perm);
    }

    permissions_vec.end_vector();
    builder_vec.end_vector();

    let params = [("d", app_domain)];

    let res = api_client
        .client
        .put(format!("{}/v1/accounts/invite", api_client.addr))
        .body(compress_zstd(builder.view())?)
        .query(&params)
        .header("Content-Encoding", "zstd")
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(access_token)),
        )
        .send()
        .await?;

    if !res.status().is_success() {
        return Err("failed 'invite' request".into());
    }

    let invite_token = res.bytes().await?;

    Ok(b64.encode(invite_token))
}

pub async fn accounts_list(
    api_client: &OrdinaryApiClient<'_>,
    proj_path: Option<&str>,
) -> Result<String, Box<dyn Error>> {
    let mut params = vec![];

    if let Some(proj_path) = proj_path {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: OrdinaryConfig = serde_json::from_str(&config_json)?;

        params.push(("d", config.domain));
    }

    let access_token = api_client.get_access(None).await?;

    tracing::info!("fetching...");
    let res = api_client
        .client
        .get(format!("{}/v1/accounts", api_client.addr))
        .query(&params)
        .header(
            "Authorization",
            format!("Bearer {}", b64.encode(access_token)),
        )
        .send()
        .await?
        .bytes()
        .await?;

    let root = flexbuffers::Reader::get_root(&res[..])?;

    let mut out = vec![];

    for account in &root.as_vector() {
        let mut account_out = vec![];

        let account_name_bytes = account
            .as_vector()
            .idx(0)
            .as_vector()
            .iter()
            .map(|v| v.as_u8())
            .collect::<Vec<u8>>();

        let account_name = std::str::from_utf8(&account_name_bytes)?;
        account_out.push(Value::from(account_name));

        for claim_field in &api_account_claims() {
            let json_val = flexbuffer_reader_to_json(
                &claim_field.kind,
                &account.as_vector().idx(claim_field.idx as usize),
            )?;
            account_out.push(json_val);
        }

        out.push(account_out);
    }

    tracing::info!("done.");

    Ok(serde_json::to_string(&out)?)
}
