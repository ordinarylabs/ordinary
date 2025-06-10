use std::{sync::Arc, time::SystemTime};

use bytes::Bytes;
use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, AeadCore, KeyInit},
};
use configinator::{
    AccessTokenConfig, AuthConfig, AuthMfa, AuthTotp, AuthTotpAlgorithm, ClientPasswordHash,
    PasswordConfig, PasswordProtocol, RefreshTokenConfig, TokenAlgorithm,
};
use std::error::Error;
use x25519_dalek::{EphemeralSecret, PublicKey};

use saferlmdb::{
    self as lmdb, Database, DatabaseOptions, Environment, ReadTransaction, WriteTransaction, put,
};

pub use opaque_ke::ServerSetup;
pub use rand::rngs::OsRng;

use totp_rs::{Algorithm, Secret, TOTP};

use crate::DefaultCipherSuite;

enum KeyAlg {
    Ed25519Pair,
    Blake2SMac256,
}

impl KeyAlg {
    fn as_byte(&self) -> u8 {
        match self {
            Self::Ed25519Pair => 0,
            Self::Blake2SMac256 => 1,
        }
    }
}

pub struct Auth {
    domain: String,

    pub config: AuthConfig,

    token_hmac_key: [u8; 32],

    token_signing_key: [u8; 32],
    pub token_verifying_key: [u8; 32],

    storage_encryption_key: [u8; 32],

    /// DB env
    env: Arc<Environment>,

    /// username -> encrypted_opaque.encrypted_mfa_secret.password_file.token_claims
    /// [u8..255] -> [u8; 128][u8; 16][u8; 24],[u8; 20][u8; 16][u8; 24],[u8; 192],[u8; ..]
    user_db: Arc<Database<'static>>,

    /// username -> state | opaque
    auth_db: Arc<Database<'static>>,
}

impl Auth {
    pub fn new(
        domain: String,
        config: Option<AuthConfig>,

        storage_encryption_key: [u8; 32],

        env: Arc<Environment>,
    ) -> Result<Self, Box<dyn Error>> {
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

        let key_db = Arc::new(Database::open(
            env.clone(),
            Some("key"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        let mut config = match config {
            Some(config) => config,
            None => AuthConfig {
                password: PasswordConfig {
                    protocol: PasswordProtocol::Opaque,
                    client_hash: ClientPasswordHash::Sha256,
                },
                mfa: AuthMfa {
                    totp: AuthTotp {
                        template: None,
                        algorithm: AuthTotpAlgorithm::Sha1,
                    },
                },
                refresh_token: RefreshTokenConfig {
                    algorithm: TokenAlgorithm::DsaEd25519,
                    lifetime: 60 * 60 * 24,
                    rotation: 60 * 60 * 24 * 7,
                },
                access_token: AccessTokenConfig {
                    algorithm: TokenAlgorithm::HmacBlake2b256,
                    lifetime: 60 * 60 * 24,
                    rotation: 60 * 60 * 24 * 7,
                    claims: vec![],
                },
            },
        };

        config.access_token.claims.sort_by(|a, b| a.idx.cmp(&b.idx));

        let txn = WriteTransaction::new(env.clone())?;

        // todo: KDF the encryption key for auth usage

        // ?? token keys are pulled/created/refreshed on initialization.
        // ?? to refresh tokens, the service will be restarted or the, auth
        // ?? field will be refreshed from the in the parent server struct.
        let (token_hmac_key, token_signing_key, token_verifying_key) = {
            let mut access = txn.access();
            let mut rng = OsRng;

            let hmac_key =
                match access.get::<[u8], [u8]>(&key_db, &[KeyAlg::Blake2SMac256.as_byte()]) {
                    Ok(kid_key) => {
                        let kid = uuid::Uuid::from_bytes(kid_key[0..16].try_into()?);

                        if let Some(timestamp) = kid.get_timestamp() {
                            if (timestamp.to_unix().0 + config.access_token.rotation as u64)
                                < SystemTime::now()
                                    .duration_since(SystemTime::UNIX_EPOCH)?
                                    .as_secs()
                            {
                                let hmac_key: [u8; 32] =
                                    XChaCha20Poly1305::generate_key(&mut rng).into();

                                let mut kid_key = uuid::Uuid::now_v7().as_bytes().to_vec();

                                kid_key.extend_from_slice(&hmac_key[..]);

                                // todo: encrypt keys with storage encryption key prior to insertion
                                access.put(
                                    &key_db,
                                    &[KeyAlg::Blake2SMac256.as_byte()],
                                    &kid_key,
                                    put::Flags::empty(),
                                )?;

                                hmac_key
                            } else {
                                let hmac_key: [u8; 32] = kid_key[16..48].try_into()?;
                                hmac_key
                            }
                        } else {
                            return Err("unreachable".into());
                        }
                    }
                    Err(_) => {
                        let hmac_key: [u8; 32] = XChaCha20Poly1305::generate_key(&mut rng).into();

                        let mut kid_key = uuid::Uuid::now_v7().as_bytes().to_vec();

                        kid_key.extend_from_slice(&hmac_key[..]);

                        // todo: encrypt keys with storage encryption key prior to insertion
                        access.put(
                            &key_db,
                            &[KeyAlg::Blake2SMac256.as_byte()],
                            &kid_key,
                            put::Flags::empty(),
                        )?;

                        hmac_key
                    }
                };

            let (signing_key, verifying_key) =
                match access.get::<[u8], [u8]>(&key_db, &[KeyAlg::Ed25519Pair.as_byte()]) {
                    Ok(kid_keys) => {
                        let kid = uuid::Uuid::from_bytes(kid_keys[0..16].try_into()?);

                        if let Some(timestamp) = kid.get_timestamp() {
                            if (timestamp.to_unix().0 + config.refresh_token.rotation as u64)
                                < SystemTime::now()
                                    .duration_since(SystemTime::UNIX_EPOCH)?
                                    .as_secs()
                            {
                                let signing_key = ed25519_dalek::SigningKey::generate(&mut rng);
                                let verifying_key = signing_key.verifying_key();

                                let mut kid_keys = uuid::Uuid::now_v7().as_bytes().to_vec();

                                kid_keys.extend_from_slice(signing_key.as_bytes());
                                kid_keys.extend_from_slice(verifying_key.as_bytes());

                                // todo: encrypt keys with storage encryption key prior to insertion
                                access.put(
                                    &key_db,
                                    &[KeyAlg::Ed25519Pair.as_byte()],
                                    &kid_keys,
                                    put::Flags::empty(),
                                )?;

                                (signing_key.to_bytes(), verifying_key.to_bytes())
                            } else {
                                let signing_key: [u8; 32] = kid_keys[16..48].try_into()?;
                                let verifying_key: [u8; 32] = kid_keys[48..80].try_into()?;

                                (signing_key, verifying_key)
                            }
                        } else {
                            return Err("unreachable".into());
                        }
                    }
                    Err(_) => {
                        let signing_key = ed25519_dalek::SigningKey::generate(&mut rng);
                        let verifying_key = signing_key.verifying_key();

                        let mut kid_keys = uuid::Uuid::now_v7().as_bytes().to_vec();

                        kid_keys.extend_from_slice(signing_key.as_bytes());
                        kid_keys.extend_from_slice(verifying_key.as_bytes());

                        // todo: encrypt keys with storage encryption key prior to insertion
                        access.put(
                            &key_db,
                            &[KeyAlg::Ed25519Pair.as_byte()],
                            &kid_keys,
                            put::Flags::empty(),
                        )?;

                        (signing_key.to_bytes(), verifying_key.to_bytes())
                    }
                };

            (hmac_key, signing_key, verifying_key)
        };

        txn.commit()?;

        Ok(Self {
            domain,
            config,

            token_hmac_key,

            token_signing_key,
            token_verifying_key,

            storage_encryption_key,

            env,
            auth_db,
            user_db,
        })
    }

    /// (username, client_start)
    pub fn registration_start(&self, payload: Bytes) -> Result<Bytes, Box<dyn Error>> {
        let username_len = payload[0];
        if username_len > payload.len() as u8 - 2 {
            return Err("invalid format".into());
        }

        let username = &payload[1..(username_len as usize) + 1];

        let txn = WriteTransaction::new(self.env.clone())?;

        let out = {
            let mut access = txn.access();

            if let Ok(_) = access.get::<[u8], [u8]>(&self.user_db, username) {
                return Err("username has already been registered.".into());
            }

            if let Ok(_) = access.get::<[u8], [u8]>(&self.auth_db, username) {
                return Err("username has already been registered.".into());
            }

            let client_start = &payload[username_len as usize + 1..];

            let mut rng = OsRng;
            let opaque = ServerSetup::<DefaultCipherSuite>::new(&mut rng);

            let out = crate::registration::server_start(&opaque, username, client_start)?;

            let serialized_opaque = opaque.serialize();

            access.put(
                &self.auth_db,
                &username[..],
                &serialized_opaque[..],
                put::Flags::empty(),
            )?;

            out
        };

        txn.commit()?;

        Ok(out)
    }

    /// (username, public_key, client_finish)
    pub fn registration_finish(&self, payload: Bytes) -> Result<(Bytes, Vec<u8>), Box<dyn Error>> {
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
        let totp_nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
        let opaque_nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();

            if access.get::<[u8], [u8]>(&self.user_db, username).is_ok() {
                return Err("username has already been registered".into());
            }

            let mut encrypted_totp_mfa_secret =
                match cipher.encrypt(&totp_nonce, totp_mfa_secret.as_ref()) {
                    Ok(v) => v,
                    Err(err) => return Err(err.to_string().into()),
                };
            encrypted_totp_mfa_secret.extend_from_slice(&totp_nonce);

            password_file.splice(0..0, encrypted_totp_mfa_secret.iter().cloned());

            let serialized_opaque = access.get::<[u8], [u8]>(&self.auth_db, &username[..])?;
            let mut encrypted_opaque = match cipher.encrypt(&opaque_nonce, serialized_opaque) {
                Ok(v) => v,
                Err(err) => return Err(err.to_string().into()),
            };
            encrypted_opaque.extend_from_slice(&opaque_nonce);

            password_file.splice(0..0, encrypted_opaque.iter().cloned());

            access.put(
                &self.user_db,
                &username[..],
                &password_file,
                put::Flags::empty(),
            )?;

            access.del_key(&self.auth_db, &username[..])?;
        }

        txn.commit()?;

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

        Ok((Bytes::from(encrypted_secret), username.to_vec()))
    }

    /// (username, client_start)
    pub fn login_start(&self, payload: Bytes) -> Result<Bytes, Box<dyn Error>> {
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

            let cipher = XChaCha20Poly1305::new(&self.storage_encryption_key.into());

            let nonce = XNonce::from_slice(&user_record[144..168]);
            let serialized_opaque = match cipher.decrypt(nonce, &user_record[0..144]) {
                Ok(v) => v,
                Err(err) => return Err(err.to_string().into()),
            };

            let opaque = match ServerSetup::<DefaultCipherSuite>::deserialize(&serialized_opaque) {
                Ok(o) => o,
                Err(e) => return Err(e.to_string().into()),
            };

            let (state, message) = crate::login::server_start(
                &opaque,
                &username,
                &user_record[228..420],
                &client_start,
            )?;

            access.put(&self.auth_db, &username, &state[..], put::Flags::empty())?;

            message
        };

        txn.commit()?;

        Ok(message)
    }

    /// (username, client_finish)
    pub fn login_finish(&self, bytes: Bytes) -> Result<Bytes, Box<dyn Error>> {
        // todo: use gets instead of bracket index
        let username_len = bytes[0];
        if username_len > bytes.len() as u8 - 2 {
            return Err("invalid format".into());
        }

        let username = bytes[1..(username_len as usize) + 1].to_vec();
        // ?? may want to send the MFA code encrypted with the session key, on a follow up request, instead.
        // ?? probably not the end of the world because already TLS, but if TLS is XiTM in some way
        // ?? the Opaque KE isn't, then encrypting with session key could add a layer over the weak SHA1 TOTP.
        let mfa_code_bytes = &bytes[(username_len as usize) + 1..(username_len as usize) + 7];
        let client_finish = bytes[username_len as usize + 7..].to_vec();

        let txn = WriteTransaction::new(self.env.clone())?;

        let refresh_token = {
            let mut access = txn.access();

            let user_record: &[u8] = access.get(&self.user_db.clone(), &username)?;

            let cipher = XChaCha20Poly1305::new(&self.storage_encryption_key.into());

            let nonce = XNonce::from_slice(&user_record[204..228]);
            let mfa_secret = match cipher.decrypt(nonce, &user_record[168..204]) {
                Ok(v) => v,
                Err(err) => return Err(err.to_string().into()),
            };

            let mfa_code = TOTP::new(
                // todo: base on config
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

    pub fn set_token_claims(&self, username: &[u8], claims: &[u8]) -> Result<(), Box<dyn Error>> {
        let claims_root = flexbuffers::Reader::get_root(claims)?;
        let mut claims_builder = flexbuffers::Builder::default();
        let mut dest = claims_builder.start_vector();

        for claim in &self.config.access_token.claims {
            let src = claims_root.as_vector().idx(claim.idx as usize);

            claim.kind.copy_to(src, &mut dest);
        }

        dest.end_vector();

        // use the username to write this to the claims
        let txn = WriteTransaction::new(self.env.clone())?;
        {
            let mut access = txn.access();
            let user_record: &[u8] = access.get(&self.user_db.clone(), &username[..])?;
            let mut user_record = user_record.to_vec();

            if user_record.len() > 420 {
                user_record.truncate(420);
            }

            user_record.extend_from_slice(claims_builder.view());

            access.put(
                &self.user_db,
                &username[..],
                &user_record[..],
                put::Flags::empty(),
            )?;
        }

        txn.commit()?;

        Ok(())
    }

    pub fn access_get(&self, refresh_token: Bytes) -> Result<Bytes, Box<dyn Error>> {
        let username = self.verify_refresh_token(&refresh_token[..])?;

        let txn = ReadTransaction::new(self.env.clone())?;
        let access = txn.access();

        let user_record: &[u8] = access.get(&self.user_db.clone(), &username[..])?;

        self.generate_access_token(&user_record[420..])
    }

    fn generate_access_token(&self, payload: &[u8]) -> Result<Bytes, Box<dyn Error>> {
        crate::token::generate_hmac(
            payload,
            self.config.access_token.lifetime,
            self.token_hmac_key,
        )
    }

    /// returns payload as bytes
    pub fn verify_access_token<'a>(&self, token: &'a [u8]) -> Result<&'a [u8], Box<dyn Error>> {
        let payload: &'a [u8] = crate::token::verify_hmac(token, self.token_hmac_key)?;
        Ok(payload)
    }

    fn generate_refresh_token(&self, username: &[u8]) -> Result<Bytes, Box<dyn Error>> {
        crate::token::generate_signed(
            username,
            self.config.refresh_token.lifetime,
            self.token_signing_key,
        )
    }

    /// returns username as bytes
    pub fn verify_refresh_token<'a>(&self, token: &'a [u8]) -> Result<&'a [u8], Box<dyn Error>> {
        let username: &'a [u8] = crate::token::verify_signed(token, self.token_verifying_key)?;
        Ok(username)
    }
}
