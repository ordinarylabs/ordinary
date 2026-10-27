// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::DefaultCipherSuite;
use anyhow::bail;
use blake2::{
    Blake2b,
    digest::{Digest, consts::U32},
};
use bytes::Bytes;
#[cfg(feature = "server")]
use chacha20poly1305::aead::Generate;
use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, KeyInit},
};
#[cfg(feature = "client")]
use opaque_ke::{ClientLogin, ClientLoginFinishParameters, CredentialResponse};
#[cfg(feature = "server")]
use opaque_ke::{
    CredentialFinalization, CredentialRequest, ServerLogin, ServerLoginParameters,
    ServerRegistration, ServerSetup,
};
use opaque_rand::rngs::OsRng;

type Blake2bVar = Blake2b<U32>;

/// (state, message)
#[cfg(feature = "server")]
pub fn server_start(
    setup: &ServerSetup<DefaultCipherSuite>,
    account_name: &str,
    password_file: &[u8],
    client_start: &[u8],
) -> anyhow::Result<(Vec<u8>, Bytes)> {
    let password_file = ServerRegistration::<DefaultCipherSuite>::deserialize(password_file)?;
    let mut rng = OsRng;
    let login_start_result = ServerLogin::start(
        &mut rng,
        setup,
        Some(password_file),
        CredentialRequest::deserialize(client_start)?,
        account_name.as_bytes(),
        ServerLoginParameters::default(),
    )?;

    Ok((
        login_start_result.state.serialize().to_vec(),
        Bytes::copy_from_slice(&login_start_result.message.serialize()[..]),
    ))
}

/// encrypted token
#[cfg(feature = "server")]
#[expect(clippy::too_many_arguments)]
pub fn server_finish(
    auth: &crate::OrdinaryAuth,
    account_id: &uuid::Uuid,
    account_str: &str,
    mfa_hash: &[u8],
    encrypted_mfa_hash: &[u8],
    mfa_hash_nonce: &[u8],
    client_finish: &[u8],
    server_start: &[u8],
) -> anyhow::Result<(Bytes, [u8; 32], Option<Bytes>)> {
    let start_state = ServerLogin::<DefaultCipherSuite>::deserialize(server_start)?;

    let finish_result = start_state.finish(
        CredentialFinalization::deserialize(client_finish)?,
        ServerLoginParameters::default(),
    )?;

    let mut hasher = Blake2bVar::new();

    hasher.update(finish_result.session_key);
    let key = hasher.finalize();

    let cipher = XChaCha20Poly1305::new(&key);

    let mfa_nonce = XNonce::try_from(mfa_hash_nonce)?;
    let mfa_hash_verifier_key_bytes = match cipher.decrypt(&mfa_nonce, encrypted_mfa_hash) {
        Ok(v) => v,
        Err(err) => bail!("{err}"),
    };

    if mfa_hash != &mfa_hash_verifier_key_bytes[0..32] {
        bail!("MFA codes do not match");
    }

    let verifier;

    let token = if mfa_hash_verifier_key_bytes.len() == 64 {
        verifier = Some(Bytes::copy_from_slice(&mfa_hash_verifier_key_bytes[32..]));
        auth.create_refresh_token(
            account_id,
            account_str,
            Some(&mfa_hash_verifier_key_bytes[32..]),
        )?
    } else {
        verifier = None;
        auth.create_refresh_token(account_id, account_str, None)?
    };

    let nonce = XNonce::generate();
    let mut ciphertext = match cipher.encrypt(&nonce, token.as_ref()) {
        Ok(v) => v,
        Err(err) => bail!("{err}"),
    };

    ciphertext.extend_from_slice(&nonce);

    Ok((Bytes::copy_from_slice(&ciphertext), key.into(), verifier))
}

/// (state, message)
#[cfg(feature = "client")]
pub fn client_start(password: &[u8]) -> anyhow::Result<(Vec<u8>, Vec<u8>)> {
    let mut rng = OsRng;

    match ClientLogin::<DefaultCipherSuite>::start(&mut rng, password) {
        Ok(login) => Ok((
            login.state.serialize().to_vec(),
            login.message.serialize().to_vec(),
        )),
        Err(err) => bail!("{err}"),
    }
}

/// (message, `session_key`)
#[cfg(feature = "client")]
pub fn client_finish(
    password: &[u8],
    client_start: &[u8],
    server_start: &[u8],
) -> anyhow::Result<(Vec<u8>, Vec<u8>)> {
    let client_login = match ClientLogin::<DefaultCipherSuite>::deserialize(client_start) {
        Ok(l) => l,
        Err(err) => bail!("{err}"),
    };

    let server_start = match CredentialResponse::deserialize(server_start) {
        Ok(s) => s,
        Err(err) => bail!("{err}"),
    };

    let mut rng = OsRng;

    match client_login.finish(
        &mut rng,
        password,
        server_start,
        ClientLoginFinishParameters::default(),
    ) {
        Ok(finish) => Ok((
            finish.message.serialize().to_vec(),
            finish.session_key.to_vec(),
        )),
        Err(err) => bail!("{err}"),
    }
}

/// token
#[cfg(feature = "client")]
pub fn decrypt_token(encrypted_token: &[u8], session_key: &[u8]) -> anyhow::Result<Bytes> {
    let mut hasher = Blake2bVar::new();

    hasher.update(session_key);
    let key = hasher.finalize();

    if encrypted_token.len() > 24 {
        let nonce_start = encrypted_token.len() - 24;

        let cipher = XChaCha20Poly1305::new(&key);
        let nonce = XNonce::try_from(&encrypted_token[nonce_start..])?;

        let plaintext = match cipher.decrypt(&nonce, encrypted_token[..nonce_start].as_ref()) {
            Ok(pt) => pt,
            Err(err) => bail!("{err}"),
        };

        Ok(Bytes::copy_from_slice(&plaintext))
    } else {
        bail!("encrypted token is not long enough to have nonce or claims")
    }
}
