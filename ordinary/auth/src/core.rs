use std::sync::Arc;

use bytes::Bytes;
use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, AeadCore, KeyInit},
};
use notatype::Kind;
use serde::{Deserialize, Serialize};
use x25519_dalek::{EphemeralSecret, PublicKey};

use saferlmdb::{
    self as lmdb, Database, DatabaseOptions, Environment, ReadTransaction, WriteTransaction, put,
};

pub use opaque_ke::ServerSetup;
pub use rand::rngs::OsRng;

use totp_rs::{Algorithm, Secret, TOTP};

#[derive(Serialize, Deserialize, Clone)]
pub struct RefreshToken {
    pub lifetime: u64,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct AccessToken {
    pub lifetime: u64,
    pub definition: Kind,
}

#[derive(Serialize, Deserialize, Clone)]
pub enum SideEffectAction {
    SetTokenFields,
    None,
}

#[derive(Serialize, Deserialize, Clone)]
pub enum SideEffect {
    Extension {
        name: String,
        action: SideEffectAction,
        idx: Option<u8>,
    },
}

#[derive(Serialize, Deserialize, Clone)]
pub struct AuthConfig {
    pub refresh_token: RefreshToken,
    pub access_token: AccessToken,

    pub on_register: Vec<SideEffect>,
}

pub struct Auth {
    domain: String,

    config: AuthConfig,

    token_hmac_key: &'static [u8],
    storage_encryption_key: [u8; 32],

    /// DB env
    env: Arc<Environment>,

    /// username -> encrypted_mfa_secret.password_file.token_fields
    /// [u8..255] -> [u8; 20][u8; 16][u8; 24],[u8; 192],[u8; ..]
    /// 252..
    user_db: Arc<Database<'static>>,

    /// username -> state
    auth_db: Arc<Database<'static>>,

    opaque: ServerSetup<crate::DefaultCipherSuite>,

    extensions_caller: flume::Sender<(u8, Bytes, oneshot::Sender<Bytes>)>,
}

impl Auth {
    pub fn new(
        domain: String,
        config: AuthConfig,

        token_hmac_key: &'static [u8],
        storage_encryption_key: [u8; 32],

        env: Arc<Environment>,
        opaque: ServerSetup<crate::DefaultCipherSuite>,

        extensions_caller: flume::Sender<(u8, Bytes, oneshot::Sender<Bytes>)>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let user_db = Arc::new(Database::open(
            env.clone(),
            Some("user"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        let auth_db = Arc::new(Database::open(
            env.clone(),
            Some("auth"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        Ok(Self {
            domain,
            config,

            token_hmac_key,
            storage_encryption_key,

            env,
            opaque,
            auth_db,
            user_db,

            extensions_caller,
        })
    }

    /// (username, client_start)
    pub fn registration_start(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        let username_len = payload[0];
        if username_len > payload.len() as u8 - 2 {
            return Err("invalid format".into());
        }

        let username = payload[1..(username_len as usize) + 1].to_vec();

        // TODO: check to see if username already exists

        let client_start = payload[username_len as usize + 1..].to_vec();

        crate::registration::server_start(&self.opaque, &username, &client_start)
    }

    /// (username, public_key, client_finish)
    pub fn registration_finish(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        let username_len = payload[0];
        if username_len > payload.len() as u8 - 2 {
            return Err("invalid format".into());
        }

        let username = &payload[1..(username_len as usize) + 1];
        let public_key: [u8; 32] =
            payload[(username_len as usize) + 1..(username_len as usize) + 33].try_into()?;

        let client_finish = &payload[username_len as usize + 33..];

        let mut password_file = crate::registration::server_finish(&client_finish)?;

        let totp_mfa_secret = Secret::generate_secret().to_bytes()?;

        let cipher = XChaCha20Poly1305::new(&self.storage_encryption_key.into());
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);

        let txn = ReadTransaction::new(self.env.clone())?;
        let access = txn.access();

        if access.get::<[u8], [u8]>(&self.user_db, username).is_ok() {
            return Err("username already registered".into());
        }

        drop(access);

        let mut encrypted_totp_mfa_secret =
            cipher.encrypt(&nonce, totp_mfa_secret.as_ref()).unwrap();
        encrypted_totp_mfa_secret.extend_from_slice(&nonce);

        password_file.splice(0..0, encrypted_totp_mfa_secret.iter().cloned());

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();

            access.put(
                &self.user_db,
                &username[..],
                &password_file,
                put::Flags::empty(),
            )?;
        }

        txn.commit()?;

        for side_effect in self.config.on_register.clone() {
            match side_effect {
                SideEffect::Extension {
                    name: _,
                    idx,
                    action,
                } => {
                    if let Some(idx) = idx {
                        let (tx, rx) = oneshot::channel();

                        self.extensions_caller
                            .send((idx, Bytes::copy_from_slice(username), tx))?;

                        let result = rx.recv()?;

                        match action {
                            SideEffectAction::None => {}
                            SideEffectAction::SetTokenFields => {
                                // todo: put this to user's token fields
                            }
                        }
                    }
                }
            }
        }

        let public_key = PublicKey::from(public_key);
        let ephemeral_secret = EphemeralSecret::random_from_rng(OsRng);
        let ephemeral_public_key = PublicKey::from(&ephemeral_secret);

        let shared_secret = ephemeral_secret.diffie_hellman(&public_key);

        let cipher = XChaCha20Poly1305::new(shared_secret.as_bytes().into());
        // ?? because shared secret is ephemeral, a null nonce might be worth considering
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);

        let mut encrypted_secret = cipher.encrypt(&nonce, totp_mfa_secret.as_ref()).unwrap();
        encrypted_secret.extend_from_slice(&nonce);
        encrypted_secret.extend_from_slice(ephemeral_public_key.as_bytes());

        Ok(Bytes::from(encrypted_secret))
    }

    /// (username, client_start)
    pub fn login_start(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        let username_len = payload[0];
        if username_len > payload.len() as u8 - 2 {
            return Err("invalid format".into());
        }

        let username = payload[1..(username_len as usize) + 1].to_vec();
        let client_start = payload[username_len as usize + 1..].to_vec();

        let txn = WriteTransaction::new(self.env.clone())?;

        let message = {
            let mut access = txn.access();

            let user_record: &[u8] = access.get(&self.user_db.clone(), &username)?;

            let (state, message) = crate::login::server_start(
                &self.opaque,
                &username,
                &user_record[60..],
                &client_start,
            )?;

            access.put(&self.auth_db, &username, &state[..], put::Flags::empty())?;

            message
        };

        txn.commit()?;

        Ok(message)
    }

    /// (username, client_finish)
    pub fn login_finish(&self, bytes: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        let username_len = bytes[0];
        if username_len > bytes.len() as u8 - 2 {
            return Err("invalid format".into());
        }

        let username = bytes[1..(username_len as usize) + 1].to_vec();
        let mfa_code_bytes = &bytes[(username_len as usize) + 1..(username_len as usize) + 7];
        let client_finish = bytes[username_len as usize + 7..].to_vec();

        let txn = WriteTransaction::new(self.env.clone())?;

        let refresh_token = {
            let mut access = txn.access();

            let user_record: &[u8] = access.get(&self.user_db.clone(), &username)?;

            let cipher = XChaCha20Poly1305::new(&self.storage_encryption_key.into());

            let nonce = XNonce::from_slice(&user_record[36..60]);
            let mfa_secret = cipher.decrypt(nonce, &user_record[0..36]).unwrap();

            let mfa_code = TOTP::new(
                // !! choosing to be fine with SHA1 for now
                // !! because many of the major MFA authenticator
                // !! apps don't support SHA256 or SHA512
                Algorithm::SHA1,
                6,
                1,
                30,
                Secret::Raw(mfa_secret).to_bytes().unwrap(),
                Some(self.domain.clone()),
                std::str::from_utf8(&username)?.to_string(),
            )?
            .generate_current()?;

            if mfa_code.as_bytes() != mfa_code_bytes {
                return Err("mfa codes do not match".into());
            }

            let server_start: &[u8] = access.get(&self.auth_db.clone(), &username)?;

            let refresh_token = self.generate_refresh_token(&username)?;

            let encrypted_refresh_token =
                crate::login::server_finish(&refresh_token[..], &client_finish, &server_start)?;

            access.del_key(&self.auth_db, &username)?;

            encrypted_refresh_token
        };

        txn.commit()?;
        return Ok(refresh_token);
    }

    pub fn reset_password_start() {
        // todo
    }

    pub fn reset_password_finish() {
        // todo
    }

    pub fn set_token_fields(&self, username: &[u8], fields: &[u8]) {
        // todo
    }

    pub fn access_get(&self, refresh_token: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        let username = self.verify_refresh_token(&refresh_token[..])?;

        let txn = ReadTransaction::new(self.env.clone())?;
        let access = txn.access();

        let user_record: &[u8] = access.get(&self.user_db.clone(), &username[..])?;

        self.generate_access_token(&user_record[252..])
    }

    fn generate_access_token(&self, payload: &[u8]) -> Result<Bytes, Box<dyn std::error::Error>> {
        crate::token::generate(
            payload,
            self.config.access_token.lifetime,
            self.token_hmac_key,
        )
    }

    /// returns payload as bytes
    pub fn verify_access_token<'a>(
        &self,
        token: &'a [u8],
    ) -> Result<&'a [u8], Box<dyn std::error::Error>> {
        let payload: &'a [u8] = crate::token::verify(token, self.token_hmac_key)?;
        Ok(payload)
    }

    fn generate_refresh_token(&self, username: &[u8]) -> Result<Bytes, Box<dyn std::error::Error>> {
        crate::token::generate(
            username,
            self.config.refresh_token.lifetime,
            self.token_hmac_key,
        )
    }

    /// returns username as bytes
    pub fn verify_refresh_token<'a>(
        &self,
        token: &'a [u8],
    ) -> Result<&'a [u8], Box<dyn std::error::Error>> {
        let username: &'a [u8] = crate::token::verify(token, self.token_hmac_key)?;
        Ok(username)
    }
}
