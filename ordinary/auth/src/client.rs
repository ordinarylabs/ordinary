use bytes::{BufMut, Bytes, BytesMut};
use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, KeyInit},
};
use x25519_dalek::{PublicKey, StaticSecret};

pub use rand::rngs::OsRng;

use totp_rs::{Algorithm, Secret, TOTP};

pub struct AuthClient {}

impl AuthClient {
    /// username_len.username.client_start
    /// (client_state, payload)
    pub fn registration_start_req(
        username: &[u8],
        password: &[u8],
    ) -> Result<(Vec<u8>, Bytes), Box<dyn std::error::Error>> {
        let (client_state, client_start) = crate::registration::client_start(password)?;

        let username_len = username.len();
        if username_len > crate::MAX_USERNAME_LEN as usize {
            return Err("username is too long".into());
        }

        let mut buf = BytesMut::with_capacity(1 + username_len + client_start.len());

        buf.put_u8(username_len as u8);
        buf.put(&username[..]);
        buf.put(&client_start[..]);

        Ok((client_state, buf.into()))
    }

    /// username_len.username.client_finish
    /// payload
    pub fn registration_finish_req(
        username: &[u8],
        password: &[u8],
        client_state: &[u8],
        server_message: &[u8],
    ) -> Result<([u8; 32], Bytes), Box<dyn std::error::Error>> {
        let client_finish =
            crate::registration::client_finish(password, client_state, server_message)?;

        let username_len = username.len();
        if username_len > crate::MAX_USERNAME_LEN as usize {
            return Err("username is too long".into());
        }

        let static_secret = StaticSecret::random_from_rng(OsRng);
        let public_key = PublicKey::from(&static_secret);

        let private_key = *static_secret.as_bytes();

        let mut buf = BytesMut::with_capacity(1 + username_len + client_finish.len());

        buf.put_u8(username_len as u8);
        buf.put(&username[..]);
        buf.put(&public_key.as_bytes()[..]);
        buf.put(&client_finish[..]);

        Ok((private_key, buf.into()))
    }

    pub fn decrypt_totp_mfa(
        response: Bytes,
        private_key: [u8; 32],
        app_name: String,
        username: String,
    ) -> Result<TOTP, Box<dyn std::error::Error>> {
        let static_secret = StaticSecret::from(private_key);
        let public_key_bytes: [u8; 32] = response[60..92].try_into()?;
        let public_key = PublicKey::from(public_key_bytes);

        let shared_secret = static_secret.diffie_hellman(&public_key);

        let cipher = XChaCha20Poly1305::new(shared_secret.as_bytes().into());

        let nonce = XNonce::from_slice(&response[36..60]);
        let secret = match cipher.decrypt(nonce, &response[0..36]) {
            Ok(secret) => secret,
            Err(err) => return Err(err.to_string().into()),
        };

        let totp = TOTP::new(
            Algorithm::SHA1,
            6,
            1,
            30,
            Secret::Raw(secret.clone()).to_bytes()?,
            Some(app_name),
            username,
        )?;

        Ok(totp)
    }

    pub fn decrypt_totp_mfa_code(
        response: Bytes,
        private_key: [u8; 32],
        app_name: String,
        username: String,
    ) -> Result<String, Box<dyn std::error::Error>> {
        let totp = Self::decrypt_totp_mfa(response, private_key, app_name, username)?;
        let code = totp.generate_current()?;
        Ok(code)
    }

    pub fn decrypt_totp_mfa_qr(
        response: Bytes,
        private_key: [u8; 32],
        app_name: String,
        username: String,
    ) -> Result<String, Box<dyn std::error::Error>> {
        let totp = Self::decrypt_totp_mfa(response, private_key, app_name, username)?;
        let code = totp.get_qr_base64()?;
        Ok(code)
    }

    /// username_len.username.client_start
    /// (client_state, payload)
    pub fn login_start_req(
        username: &[u8],
        password: &[u8],
    ) -> Result<(Vec<u8>, Bytes), Box<dyn std::error::Error>> {
        let (client_state, client_start) = crate::login::client_start(password)?;

        let username_len = username.len();
        if username_len > crate::MAX_USERNAME_LEN as usize {
            return Err("username is too long".into());
        }

        let mut buf = BytesMut::with_capacity(1 + username_len + client_start.len());

        buf.put_u8(username_len as u8);
        buf.put(&username[..]);
        buf.put(&client_start[..]);

        Ok((client_state, buf.into()))
    }

    /// username_len.username.client_finish
    /// payload
    pub fn login_finish_req(
        username: &[u8],
        password: &[u8],
        mfa_code: String,
        client_state: &[u8],
        server_message: &[u8],
    ) -> Result<(Bytes, Vec<u8>), Box<dyn std::error::Error>> {
        let (client_finish, session_key) =
            crate::login::client_finish(password, client_state, server_message)?;

        let username_len = username.len();
        if username_len > crate::MAX_USERNAME_LEN as usize {
            return Err("username is too long".into());
        }

        let mut buf = BytesMut::with_capacity(1 + username_len + client_finish.len());

        buf.put_u8(username_len as u8);
        buf.put(username);
        buf.put(mfa_code.as_bytes());
        buf.put(&client_finish[..]);

        Ok((buf.into(), session_key))
    }

    pub fn decrypt_token(
        response: Bytes,
        session_key: &[u8],
    ) -> Result<Bytes, Box<dyn std::error::Error>> {
        crate::login::decrypt_token(&response, session_key)
    }

    /// refresh_token
    pub fn access_get_req(refresh_token: &[u8]) -> Bytes {
        Bytes::copy_from_slice(refresh_token)
    }
}
