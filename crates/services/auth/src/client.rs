use bytes::{BufMut, Bytes, BytesMut};
use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, KeyInit},
};
use qrcodegen::QrCode;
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
        let qr: QrCode = QrCode::encode_text(&totp.get_url(), qrcodegen::QrCodeEcc::Medium)?;

        let svg = to_svg_string(&qr, 4);
        Ok(svg)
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
        // ?? might be worth having some kind of hash ratcheting
        // ?? session key, to add a layer of obfuscation. short
        // ?? TTLs and TLS should be fine for now.
        Bytes::copy_from_slice(refresh_token)
    }
}

// copied from qrcodegen examples https://github.com/nayuki/QR-Code-generator/blob/2c9044de6b049ca25cb3cd1649ed7e27aa055138/rust/examples/qrcodegen-demo.rs#L169
fn to_svg_string(qr: &QrCode, border: i32) -> String {
    assert!(border >= 0, "Border must be non-negative");
    let mut result = String::new();
    // result += "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";
    // result += "<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\">\n";
    let dimension = qr
        .size()
        .checked_add(border.checked_mul(2).unwrap())
        .unwrap();
    result += &format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" version=\"1.1\" viewBox=\"0 0 {0} {0}\" stroke=\"none\">\n",
        dimension
    );
    result += "\t<rect width=\"100%\" height=\"100%\" fill=\"#FFFFFF\"/>\n";
    result += "\t<path d=\"";
    for y in 0..qr.size() {
        for x in 0..qr.size() {
            if qr.get_module(x, y) {
                if x != 0 || y != 0 {
                    result += " ";
                }
                result += &format!("M{},{}h1v1h-1z", x + border, y + border);
            }
        }
    }
    result += "\" fill=\"#000000\"/>\n";
    result += "</svg>\n";
    result
}
