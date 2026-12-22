// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use blake2::{
    Blake2b,
    digest::{Digest, consts::U32},
};
use bytes::{BufMut, Bytes, BytesMut};
use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, Generate, KeyInit},
};
use qrcodegen::QrCode;
use x25519_dalek::{PublicKey, StaticSecret};

use totp_rs::{Algorithm, Totp};

use crate::{OrdinaryAccount, ZEROED_KEY};
use anyhow::bail;
use std::fmt::Write;
use uuid::Uuid;

#[derive(thiserror::Error, Debug)]
pub enum OrdinaryAuthClientError {
    #[error("conflict: '{0}' already exists")]
    AccountAlreadyExists(String),
    #[error("account '{0}' not found")]
    AccountNotFound(String),
    #[error("account '{0}' {1} deleted")]
    AccountDeleted(String, Uuid),
    #[error("unauthorized: {0}")]
    Unauthorized(&'static str),
    #[error("formatting: {0}")]
    Formatting(&'static str),
    #[error("invalid recovery code")]
    InvalidRecoveryCode,
    #[error("non-contributory shared secret")]
    NonContributorySharedSecret,
    #[error("account mismatch")]
    AccountMismatch,
    #[error("failed to encrypt")]
    EncryptError,
    #[error("failed to decrypt")]
    DecryptError,
    #[error("not configured: {0}")]
    NotConfigured(&'static str),
    #[error("(FlexBuffers) {0}")]
    FlexBuffersReaderError(#[from] flexbuffers::ReaderError),
    #[error(transparent)]
    Anyhow(#[from] anyhow::Error),
    #[error(transparent)]
    Utf8Error(#[from] std::str::Utf8Error),
    #[error(transparent)]
    TryFromSliceError(#[from] std::array::TryFromSliceError),
    #[error(transparent)]
    UuidError(#[from] uuid::Error),
    #[error(transparent)]
    OpaqueProtocolError(#[from] opaque_ke::errors::ProtocolError),
    #[error(transparent)]
    TotpError(#[from] totp_rs::TotpError),
    #[error(transparent)]
    AeadError(#[from] aead::Error),
}

type Blake2bVar = Blake2b<U32>;

pub struct AuthClient {}

impl AuthClient {
    /// returns: `(client_state, request)`
    pub fn registration_start_req(
        account: &OrdinaryAccount,
        password: &[u8],
    ) -> anyhow::Result<(Vec<u8>, Bytes)> {
        let (client_state, client_start) = crate::registration::client_start(password)?;

        let account_str = account.validate()?;
        let account = account_str.as_bytes();
        let account_len = account.len();

        let mut buf = BytesMut::with_capacity(1 + account_len + 32);

        buf.put_u8(u8::try_from(account_len)?);
        buf.put(account);
        buf.put(&client_start[..]);

        Ok((client_state, buf.into()))
    }

    /// returns: `(private_key, request)`
    pub fn registration_finish_req(
        account: &OrdinaryAccount,
        password: &[u8],
        client_state: &[u8],
        server_message: &[u8],
    ) -> anyhow::Result<([u8; 32], Bytes)> {
        let client_finish =
            crate::registration::client_finish(password, client_state, server_message)?;

        let account_str = account.validate()?;
        let account = account_str.as_bytes();
        let account_len = account.len();

        let static_secret = StaticSecret::random();
        let public_key = PublicKey::from(&static_secret);

        let private_key = *static_secret.as_bytes();

        let mut buf = BytesMut::with_capacity(1 + account_len + client_finish.len());

        buf.put_u8(u8::try_from(account_len)?);
        buf.put(account);
        buf.put(&public_key.as_bytes()[..]);
        buf.put(&client_finish[..]);

        Ok((private_key, buf.into()))
    }

    pub fn decrypt_totp_mfa(
        response: &Bytes,
        private_key: [u8; 32],
        app_name: String,
        account: String,
    ) -> anyhow::Result<(Totp, String)> {
        let static_secret = StaticSecret::from(private_key);
        let public_key_bytes: [u8; 32] = response[115..147].try_into()?;

        if public_key_bytes == ZEROED_KEY {
            bail!("public key cannot be all 0s");
        }

        let public_key = PublicKey::from(public_key_bytes);
        let shared_secret = static_secret.diffie_hellman(&public_key);

        if !shared_secret.was_contributory() {
            bail!("non-contributory shared secret");
        }

        let cipher = XChaCha20Poly1305::new(shared_secret.as_bytes().into());

        let nonce = XNonce::try_from(&response[91..115])?;
        let (secret, codes) = match cipher.decrypt(&nonce, &response[0..91]) {
            Ok(secret_and_codes) => (
                secret_and_codes[0..20].to_vec(),
                std::str::from_utf8(&secret_and_codes[20..])?.to_string(),
            ),
            Err(err) => bail!("{err}"),
        };

        let totp = totp_rs::Builder::new()
            .with_algorithm(Algorithm::SHA1)
            .with_secret(secret.as_slice())
            .with_issuer(Some(app_name))
            .with_account_name(account)
            .build()?;

        Ok((totp, codes))
    }

    pub fn decrypt_totp_mfa_code(
        response: &Bytes,
        private_key: [u8; 32],
        app_name: String,
        account: String,
    ) -> anyhow::Result<(String, String)> {
        let (totp, recovery_codes) =
            Self::decrypt_totp_mfa(response, private_key, app_name, account)?;
        let mfa_code = totp.generate_current().to_string();
        Ok((mfa_code, recovery_codes))
    }

    pub fn decrypt_totp_mfa_to_qr_svg(
        response: &Bytes,
        private_key: [u8; 32],
        app_name: String,
        account: String,
    ) -> anyhow::Result<(String, String, String)> {
        let (totp, recovery_codes) =
            Self::decrypt_totp_mfa(response, private_key, app_name, account)?;
        let qr: QrCode = QrCode::encode_text(&totp.to_url()?, qrcodegen::QrCodeEcc::Medium)?;

        let svg = to_svg_string(&qr)?;
        Ok((svg, recovery_codes, totp.secret().to_base32()))
    }

    /// returns: `(client_state, request)`
    pub fn login_start_req(
        account: &OrdinaryAccount,
        password: &[u8],
    ) -> anyhow::Result<(Vec<u8>, Bytes)> {
        let (client_state, client_start) = crate::login::client_start(password)?;

        let account_str = account.validate()?;
        let account = account_str.as_bytes();
        let account_len = account.len();

        let mut buf = BytesMut::with_capacity(1 + account_len + client_start.len());

        buf.put_u8(u8::try_from(account_len)?);
        buf.put(account);
        buf.put(&client_start[..]);

        Ok((client_state, buf.into()))
    }

    /// returns: `(request, session_key)`
    pub fn login_finish_req(
        account: &OrdinaryAccount,
        password: &[u8],
        mfa_hash: &[u8],
        client_state: &[u8],
        server_message: &[u8],
        client_verifier: Option<&[u8]>,
    ) -> anyhow::Result<(Bytes, Vec<u8>)> {
        let (client_finish, session_key) =
            crate::login::client_finish(password, client_state, server_message)?;

        let account_str = account.validate()?;
        let account = account_str.as_bytes();
        let account_len = account.len();

        let mut buf = BytesMut::with_capacity(1 + account_len + 32 + 32 + 16 + 24 + 64);

        buf.put_u8(u8::try_from(account_len)?);
        buf.put(account);

        let mut hasher = Blake2bVar::new();

        hasher.update(session_key.as_slice());
        let key = hasher.finalize();

        let cipher = XChaCha20Poly1305::new(&key);

        let mut mfa_hash_verifier_and_verifier_pub_key = BytesMut::with_capacity(64);
        mfa_hash_verifier_and_verifier_pub_key.put(mfa_hash);

        if let Some(client_verifier) = client_verifier {
            mfa_hash_verifier_and_verifier_pub_key.put(client_verifier);
        }

        let nonce = XNonce::generate();
        let mut encrypted_mfa_hash =
            match cipher.encrypt(&nonce, &mfa_hash_verifier_and_verifier_pub_key[..]) {
                Ok(e) => e,
                Err(err) => bail!("{err}"),
            };
        encrypted_mfa_hash.extend_from_slice(&nonce);

        buf.put(&encrypted_mfa_hash[..]);
        buf.put(&client_finish[..]);

        Ok((buf.into(), session_key))
    }

    pub fn decrypt_token(response: &Bytes, session_key: &[u8]) -> anyhow::Result<Bytes> {
        let bytes = crate::login::decrypt_token(response, session_key)?;
        Ok(bytes)
    }

    pub fn reset_password_login_start_req(
        account: &OrdinaryAccount,
        password: &[u8],
    ) -> anyhow::Result<(Vec<u8>, Bytes)> {
        Self::login_start_req(account, password)
    }

    pub fn reset_password_login_finish_req(
        account: &OrdinaryAccount,
        password: &[u8],
        mfa_hash: &[u8],
        client_state: &[u8],
        server_message: &[u8],
        client_verifier: Option<&[u8]>,
    ) -> anyhow::Result<(Bytes, Vec<u8>)> {
        Self::login_finish_req(
            account,
            password,
            mfa_hash,
            client_state,
            server_message,
            client_verifier,
        )
    }

    pub fn password_reset_registration_start_req(
        account: &OrdinaryAccount,
        password: &[u8],
    ) -> anyhow::Result<(Vec<u8>, Bytes)> {
        Self::registration_start_req(account, password)
    }

    pub fn password_reset_registration_finish_req(
        account: &OrdinaryAccount,
        password: &[u8],
        client_state: &[u8],
        server_message: &[u8],
    ) -> anyhow::Result<Bytes> {
        let (_, req) =
            Self::registration_finish_req(account, password, client_state, server_message)?;

        Ok(req)
    }

    pub fn forgot_password_start_req(
        account: &OrdinaryAccount,
        new_password: &[u8],
        recovery_code: &[u8],
    ) -> anyhow::Result<(Vec<u8>, Bytes)> {
        let (state, payload) = Self::registration_start_req(account, new_password)?;

        let mut payload: BytesMut = payload.into();
        payload.extend_from_slice(recovery_code);

        Ok((state, payload.into()))
    }

    pub fn forgot_password_finish_req(
        account: &OrdinaryAccount,
        new_password: &[u8],
        client_state: &[u8],
        server_message: &[u8],
        recovery_code: &[u8],
    ) -> anyhow::Result<Bytes> {
        let (_, payload) =
            Self::registration_finish_req(account, new_password, client_state, server_message)?;

        let mut payload: BytesMut = payload.into();
        payload.extend_from_slice(recovery_code);

        Ok(payload.into())
    }

    pub fn reset_totp_mfa_start_req(
        account: &OrdinaryAccount,
        password: &[u8],
    ) -> anyhow::Result<(Vec<u8>, Bytes)> {
        Self::login_start_req(account, password)
    }

    pub fn reset_totp_mfa_finish_req(
        account: &OrdinaryAccount,
        password: &[u8],
        mfa_hash: &[u8],
        client_state: &[u8],
        server_message: &[u8],
    ) -> anyhow::Result<(Bytes, Vec<u8>)> {
        Self::login_finish_req(
            account,
            password,
            mfa_hash,
            client_state,
            server_message,
            None,
        )
    }

    pub fn decrypt_reset_totp_mfa(
        response: &Bytes,
        session_key: &[u8],
        app_name: String,
        account: String,
    ) -> anyhow::Result<Totp> {
        let secret = crate::login::decrypt_token(response, session_key)?;

        let totp = totp_rs::Builder::new()
            .with_algorithm(Algorithm::SHA1)
            .with_secret(secret.as_ref())
            .with_issuer(Some(app_name))
            .with_account_name(account)
            .build()?;

        Ok(totp)
    }

    pub fn decrypt_reset_totp_mfa_code(
        response: &Bytes,
        session_key: &[u8],
        app_name: String,
        account: String,
    ) -> anyhow::Result<String> {
        let totp = Self::decrypt_reset_totp_mfa(response, session_key, app_name, account)?;
        let mfa_code = totp.generate_current().to_string();

        Ok(mfa_code)
    }

    pub fn decrypt_reset_totp_mfa_to_qr_svg(
        response: &Bytes,
        session_key: &[u8],
        app_name: String,
        account: String,
    ) -> anyhow::Result<String> {
        let totp = Self::decrypt_reset_totp_mfa(response, session_key, app_name, account)?;

        let qr: QrCode = QrCode::encode_text(&totp.to_url()?, qrcodegen::QrCodeEcc::Medium)?;
        let svg = to_svg_string(&qr)?;

        Ok(svg)
    }

    pub fn lost_totp_mfa_start_req(
        account: &OrdinaryAccount,
        password: &[u8],
        recovery_code: &[u8],
    ) -> anyhow::Result<(Vec<u8>, Bytes)> {
        let (state, payload) = Self::login_start_req(account, password)?;

        let mut payload: BytesMut = payload.into();
        payload.extend_from_slice(recovery_code);

        Ok((state, payload.into()))
    }

    pub fn lost_totp_mfa_finish_req(
        account: &OrdinaryAccount,
        password: &[u8],
        client_state: &[u8],
        server_message: &[u8],
        recovery_code: &[u8],
    ) -> anyhow::Result<(Bytes, Vec<u8>)> {
        let (payload, session_key) = Self::login_finish_req(
            account,
            password,
            &[0u8; 32][..],
            client_state,
            server_message,
            None,
        )?;

        let mut payload: BytesMut = payload.into();
        payload.extend_from_slice(recovery_code);

        Ok((payload.into(), session_key))
    }

    pub fn decrypt_lost_totp_mfa(
        response: &Bytes,
        session_key: &[u8],
        app_name: String,
        account: String,
    ) -> anyhow::Result<Totp> {
        Self::decrypt_reset_totp_mfa(response, session_key, app_name, account)
    }

    pub fn decrypt_lost_totp_mfa_code(
        response: &Bytes,
        session_key: &[u8],
        app_name: String,
        account: String,
    ) -> anyhow::Result<String> {
        Self::decrypt_reset_totp_mfa_code(response, session_key, app_name, account)
    }

    pub fn decrypt_lost_totp_mfa_to_qr_svg(
        response: &Bytes,
        session_key: &[u8],
        app_name: String,
        account: String,
    ) -> anyhow::Result<String> {
        Self::decrypt_reset_totp_mfa_to_qr_svg(response, session_key, app_name, account)
    }

    pub fn reset_recovery_codes_start_req(
        account: &OrdinaryAccount,
        password: &[u8],
    ) -> anyhow::Result<(Vec<u8>, Bytes)> {
        Self::login_start_req(account, password)
    }

    pub fn reset_recovery_codes_finish_req(
        account: &OrdinaryAccount,
        password: &[u8],
        mfa_hash: &[u8],
        client_state: &[u8],
        server_message: &[u8],
    ) -> anyhow::Result<(Bytes, Vec<u8>)> {
        Self::login_finish_req(
            account,
            password,
            mfa_hash,
            client_state,
            server_message,
            None,
        )
    }

    pub fn decrypt_reset_recovery_codes(
        response: &Bytes,
        session_key: &[u8],
    ) -> anyhow::Result<String> {
        let codes = crate::login::decrypt_token(response, session_key)?;
        let codes_str = std::str::from_utf8(&codes)?.to_string();

        Ok(codes_str)
    }

    pub fn delete_account_start_req(
        account: &OrdinaryAccount,
        password: &[u8],
    ) -> anyhow::Result<(Vec<u8>, Bytes)> {
        Self::login_start_req(account, password)
    }

    pub fn delete_account_finish_req(
        account: &OrdinaryAccount,
        password: &[u8],
        mfa_hash: &[u8],
        client_state: &[u8],
        server_message: &[u8],
    ) -> anyhow::Result<Bytes> {
        let (req, _) = Self::login_finish_req(
            account,
            password,
            mfa_hash,
            client_state,
            server_message,
            None,
        )?;

        Ok(req)
    }
}

fn to_svg_string(qr: &QrCode) -> anyhow::Result<String> {
    let dark = false;
    let mut result = String::new();

    let dimension = qr.size();

    let background_color = if dark { "#000000" } else { "#FFFFFF" };
    let code_color = if dark { "#FFFFFF" } else { "#000000" };

    writeln!(
        result,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" version=\"1.1\" viewBox=\"0 0 {dimension} {dimension}\" stroke=\"none\">"
    )?;
    writeln!(
        result,
        "\t<rect width=\"100%\" height=\"100%\" fill=\"{background_color}\"/>\n"
    )?;
    result += "\t<path d=\"";
    for y in 0..dimension {
        for x in 0..dimension {
            if qr.get_module(x, y) {
                if x != 0 || y != 0 {
                    result += " ";
                }
                write!(result, "M{x},{y}h1v1h-1z")?;
            }
        }
    }
    writeln!(result, "\" fill=\"{code_color}\"/>\n</svg>")?;

    Ok(result)
}
