use std::{sync::Arc, time::SystemTime};

use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
};
use bytes::Bytes;
use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, AeadCore},
};
use configinator::{
    AccessTokenConfig, AuthConfig, ClientPasswordHash, InviteMode, MfaConfig, PasswordConfig,
    PasswordProtocol, RefreshTokenConfig, TokenAlgorithm, TotpAlgorithm, TotpConfig,
};
use flexbuffers::VectorReader;
use std::error::Error;
use tracing::instrument;
use uuid::Uuid;
use x25519_dalek::{EphemeralSecret, PublicKey};

use saferlmdb::{
    self as lmdb, Database, DatabaseOptions, Environment, ReadTransaction, WriteTransaction, put,
};

pub use opaque_ke::ServerSetup;
pub use rand::rngs::OsRng;

use totp_rs::{Algorithm, Secret, TOTP};

use crate::{DefaultCipherSuite, keys::decrypt_256_bit_key, token::generate_hmac};
use crate::{
    keys::{KeyAlg, decrypt_ed25519_pair, generate_256_bit_key, generate_ed25519_pair},
    token::extract_signed_no_check,
};

use sha2::{Digest, Sha256};

pub struct Auth {
    domain: String,

    pub config: AuthConfig,

    totp_alg: Algorithm,

    token_hmac_key: [u8; 32],

    token_signing_key: [u8; 32],
    pub token_verifying_key: [u8; 32],

    storage_encryption_key: [u8; 32],

    /// DB env
    env: Arc<Environment>,

    /// account -> encrypted_opaque.encrypted_mfa_secret.password_file.token_claims
    /// [u8..255] -> [u8; 128][u8; 16][u8; 24],[u8; 20][u8; 16][u8; 24],[u8; 192],[u8; ..]
    account_db: Arc<Database<'static>>,

    /// account -> state | opaque
    auth_db: Arc<Database<'static>>,

    /// token_id -> []
    invite_db: Arc<Database<'static>>,

    /// account -> recovery_codes
    recovery_db: Arc<Database<'static>>,
}

impl Auth {
    pub fn new(
        domain: String,
        config: Option<AuthConfig>,

        storage_encryption_key: [u8; 32],

        env: Arc<Environment>,
    ) -> Result<Self, Box<dyn Error>> {
        let account_db = Arc::new(Database::open(
            env.clone(),
            Some("user"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        let auth_db = Arc::new(Database::open(
            env.clone(),
            Some("auth"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        let invite_db = Arc::new(Database::open(
            env.clone(),
            Some("invite"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        let recovery_db = Arc::new(Database::open(
            env.clone(),
            Some("recovery"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        // alg_byte -> uuid.nonce.encrypted_key(s)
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
                },
                mfa: MfaConfig {
                    totp: TotpConfig {
                        template: None,
                        algorithm: TotpAlgorithm::Sha1,
                    },
                },
                refresh_token: RefreshTokenConfig {
                    algorithm: TokenAlgorithm::DsaEd25519,
                    lifetime: 60 * 60 * 24 * 7,
                    rotation: 60 * 60 * 24 * 30,
                },
                access_token: AccessTokenConfig {
                    algorithm: TokenAlgorithm::HmacBlake2b256,
                    lifetime: 60 * 60 * 24,
                    rotation: 60 * 60 * 24 * 7,
                    claims: vec![],
                },
                client_hash: ClientPasswordHash::Sha256,
                cookies_enabled: true,
                invite: None,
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

            use chacha20poly1305::aead::KeyInit;
            let cipher = XChaCha20Poly1305::new(&storage_encryption_key.into());

            let hmac_key = match access
                .get::<[u8], [u8]>(&key_db, &[KeyAlg::Blake2SMac256.as_byte()])
            {
                Ok(kid_key) => {
                    let (kid, curr_key) = decrypt_256_bit_key(&cipher, kid_key)?;

                    if let Some(timestamp) = kid.get_timestamp() {
                        if (timestamp.to_unix().0 + config.access_token.rotation as u64)
                            < SystemTime::now()
                                .duration_since(SystemTime::UNIX_EPOCH)?
                                .as_secs()
                        {
                            let (kid_key, new_key, _kid) = generate_256_bit_key(&cipher, &mut rng)?;

                            access.put(
                                &key_db,
                                &[KeyAlg::Blake2SMac256.as_byte()],
                                &kid_key,
                                put::Flags::empty(),
                            )?;

                            new_key
                        } else {
                            curr_key
                        }
                    } else {
                        curr_key
                    }
                }
                Err(_) => {
                    let (kid_key, hmac_key, _kid) = generate_256_bit_key(&cipher, &mut rng)?;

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
                        let (kid, curr_signing_key, curr_verifying_key) =
                            decrypt_ed25519_pair(&cipher, kid_keys)?;

                        if let Some(timestamp) = kid.get_timestamp() {
                            if (timestamp.to_unix().0 + config.refresh_token.rotation as u64)
                                < SystemTime::now()
                                    .duration_since(SystemTime::UNIX_EPOCH)?
                                    .as_secs()
                            {
                                let (kid_keys, new_signing_key, new_verifying_key, _kid) =
                                    generate_ed25519_pair(&cipher, &mut rng)?;

                                access.put(
                                    &key_db,
                                    &[KeyAlg::Ed25519Pair.as_byte()],
                                    &kid_keys,
                                    put::Flags::empty(),
                                )?;

                                (new_signing_key, new_verifying_key)
                            } else {
                                (curr_signing_key, curr_verifying_key)
                            }
                        } else {
                            (curr_signing_key, curr_verifying_key)
                        }
                    }
                    Err(_) => {
                        let (kid_keys, signing_key, verifying_key, _kid) =
                            generate_ed25519_pair(&cipher, &mut rng)?;

                        access.put(
                            &key_db,
                            &[KeyAlg::Ed25519Pair.as_byte()],
                            &kid_keys,
                            put::Flags::empty(),
                        )?;

                        (signing_key, verifying_key)
                    }
                };

            (hmac_key, signing_key, verifying_key)
        };

        txn.commit()?;

        // todo: if invite config / run the cleanup on an interval.
        // todo: remove all uuid7s whose timestamp + config.lifetime
        // todo: is less than now.

        Ok(Self {
            domain,

            totp_alg: match &config.mfa.totp.algorithm {
                TotpAlgorithm::Sha1 => Algorithm::SHA1,
            },
            config,

            token_hmac_key,

            token_signing_key,
            token_verifying_key,

            storage_encryption_key,

            env,
            auth_db,
            account_db,
            invite_db,
            recovery_db,
        })
    }

    /// (account, client_start)
    #[instrument(skip(self, payload), err)]
    pub fn registration_start(
        &self,
        payload: Bytes,
        existing_account: Option<&str>,
    ) -> Result<Bytes, Box<dyn Error>> {
        if let Some(account_len) = payload.get(0) {
            let account_len = *account_len as usize;

            if account_len > payload.len() - (1 + 32) {
                return Err("invalid format".into());
            }

            let account = &payload[1..account_len + 1];
            let account_str = std::str::from_utf8(account)?;

            if let Some(existing_account) = existing_account {
                if existing_account != account_str {
                    return Err("account mismatch".into());
                }
            }

            tracing::info!(account = account_str);

            if self.config.invite.is_some() && existing_account.is_none() {
                let invite_token = &payload[account_len + 1 + 32..];
                self.invite_check(invite_token)?;
            }

            let txn = WriteTransaction::new(self.env.clone())?;

            let out = {
                let mut access = txn.access();

                if existing_account.is_none() {
                    if let Ok(_) = access.get::<[u8], [u8]>(&self.account_db, account) {
                        return Err("account has already been registered.".into());
                    }

                    if let Ok(_) = access.get::<[u8], [u8]>(&self.auth_db, account) {
                        return Err("account has already been registered.".into());
                    }
                }

                let client_start = &payload[account_len + 1..account_len + 1 + 32];

                let mut rng = OsRng;
                let opaque = ServerSetup::<DefaultCipherSuite>::new(&mut rng);

                let out = crate::registration::server_start(&opaque, account, client_start)?;

                let serialized_opaque = opaque.serialize();

                access.put(
                    &self.auth_db,
                    &account[..],
                    &serialized_opaque[..],
                    put::Flags::empty(),
                )?;

                out
            };

            txn.commit()?;

            return Ok(out);
        }

        Err("invalid payload of len 0".into())
    }

    /// (account, public_key, client_finish)
    #[instrument(skip(self, payload), err)]
    pub fn registration_finish(
        &self,
        payload: Bytes,
        existing_account: Option<&str>,
    ) -> Result<(Bytes, Vec<u8>), Box<dyn Error>> {
        if let Some(account_len) = payload.get(0) {
            let account_len = *account_len as usize;

            if account_len > payload.len() - 2 {
                return Err("invalid format".into());
            }

            let account = &payload[1..account_len + 1];
            let account_str = std::str::from_utf8(account)?;

            if let Some(existing_account) = existing_account {
                if existing_account != account_str {
                    return Err("account mismatch".into());
                }
            }

            tracing::info!(account = account_str);

            let public_key: [u8; 32] = payload[account_len + 1..account_len + 33].try_into()?;

            let client_finish = &payload[account_len + 33..];

            let mut password_file = crate::registration::server_finish(&client_finish)?;

            use chacha20poly1305::aead::KeyInit;
            let cipher = XChaCha20Poly1305::new(&self.storage_encryption_key.into());
            let totp_nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
            let opaque_nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);

            let txn = WriteTransaction::new(self.env.clone())?;

            let (mut totp_mfa_secret, recovery_codes) = {
                let mut access = txn.access();

                let (totp_mfa_secret, recovery_codes) = if existing_account.is_none() {
                    if access.get::<[u8], [u8]>(&self.account_db, account).is_ok() {
                        return Err("account has already been registered".into());
                    }

                    // len == 20
                    let totp_mfa_secret = Secret::generate_secret().to_bytes()?;

                    let mut encrypted_totp_mfa_secret =
                        match cipher.encrypt(&totp_nonce, totp_mfa_secret.as_ref()) {
                            Ok(v) => v,
                            Err(err) => return Err(err.to_string().into()),
                        };
                    encrypted_totp_mfa_secret.extend_from_slice(&totp_nonce);

                    password_file.splice(0..0, encrypted_totp_mfa_secret.iter().cloned());

                    let serialized_opaque =
                        access.get::<[u8], [u8]>(&self.auth_db, &account[..])?;
                    let mut encrypted_opaque =
                        match cipher.encrypt(&opaque_nonce, serialized_opaque) {
                            Ok(v) => v,
                            Err(err) => return Err(err.to_string().into()),
                        };
                    encrypted_opaque.extend_from_slice(&opaque_nonce);

                    password_file.splice(0..0, encrypted_opaque.iter().cloned());

                    let mut empty_claims_builder =
                        flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
                    let empty_claims_vec = empty_claims_builder.start_vector();
                    empty_claims_vec.end_vector();

                    password_file.extend_from_slice(empty_claims_builder.view());

                    // total len == 110
                    let mut recovery_codes = String::new();

                    let mut recovery_code_hashes_builder =
                        flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
                    let mut recovery_code_hashes_builder_vec =
                        recovery_code_hashes_builder.start_vector();

                    // todo: have a second KDF'd hashed set of recovery codes
                    // todo: so that user experiences one code entry, but the
                    // todo: SHA256 of the code is checked on `start_` request.
                    // todo: (both are cleaned up on finish).
                    //
                    // ?? this approach should prevent an active attacker from
                    // ?? determining the actual recovery code, which is needed
                    // ?? to complete any recovery step.
                    //
                    // !! stored as:
                    // !! - start, Argon2(SHA256(recovery_code))[]
                    // !! - finish, Argon2(recovery_code)[]
                    //
                    // * any time the plaintext recovery_code is sent, it should
                    // * be deleted, even if the recovery operation fails.

                    let argon2 = Argon2::default();

                    for _ in 0..5 {
                        // len == 22
                        let random_code = SaltString::generate(&mut OsRng);
                        recovery_codes = format!("{recovery_codes}{}", random_code.as_str());

                        let salt = SaltString::generate(&mut OsRng);

                        // len == 11
                        let mut code1 = String::new();
                        let mut code2 = String::new();

                        for (i, c) in random_code.to_string().chars().enumerate() {
                            if i < 11 {
                                code1 = format!("{code1}{c}");
                            } else {
                                code2 = format!("{code2}{c}");
                            }
                        }

                        let recovery_code1_hash = argon2
                            .hash_password(code1.as_bytes(), &salt)
                            .unwrap()
                            .to_string();

                        let recovery_code2_hash = argon2
                            .hash_password(code2.as_bytes(), &salt)
                            .unwrap()
                            .to_string();

                        recovery_code_hashes_builder_vec.push(recovery_code1_hash.as_str());
                        recovery_code_hashes_builder_vec.push(recovery_code2_hash.as_str());
                    }

                    recovery_code_hashes_builder_vec.end_vector();

                    access.put(
                        &self.recovery_db,
                        &account[..],
                        recovery_code_hashes_builder.view(),
                        put::Flags::empty(),
                    )?;

                    (totp_mfa_secret, recovery_codes)
                } else {
                    let account_record: &[u8] = access.get(&self.account_db, &account[..])?;

                    password_file.splice(0..0, account_record[168..228].iter().cloned());

                    let serialized_opaque =
                        access.get::<[u8], [u8]>(&self.auth_db, &account[..])?;
                    let mut encrypted_opaque =
                        match cipher.encrypt(&opaque_nonce, serialized_opaque) {
                            Ok(v) => v,
                            Err(err) => return Err(err.to_string().into()),
                        };
                    encrypted_opaque.extend_from_slice(&opaque_nonce);

                    password_file.splice(0..0, encrypted_opaque.iter().cloned());

                    password_file.extend_from_slice(&account_record[420..]);

                    (vec![], String::new())
                };

                access.put(
                    &self.account_db,
                    &account[..],
                    &password_file,
                    put::Flags::empty(),
                )?;

                access.del_key(&self.auth_db, &account[..])?;

                (totp_mfa_secret, recovery_codes)
            };

            txn.commit()?;

            if existing_account.is_none() {
                let public_key = PublicKey::from(public_key);
                let ephemeral_secret = EphemeralSecret::random_from_rng(OsRng);
                let ephemeral_public_key = PublicKey::from(&ephemeral_secret);

                let shared_secret = ephemeral_secret.diffie_hellman(&public_key);

                let cipher = XChaCha20Poly1305::new(shared_secret.as_bytes().into());
                let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);

                totp_mfa_secret.extend_from_slice(recovery_codes.as_bytes());

                let mut encrypted_secret =
                    cipher.encrypt(&nonce, totp_mfa_secret.as_ref()).unwrap();
                encrypted_secret.extend_from_slice(&nonce);
                encrypted_secret.extend_from_slice(ephemeral_public_key.as_bytes());

                return Ok((Bytes::from(encrypted_secret), account.to_vec()));
            } else {
                return Ok((Bytes::new(), account.to_vec()));
            }
        }

        Err("invalid payload of len 0".into())
    }

    /// (account, client_start)
    #[instrument(skip(self, payload), err)]
    pub fn login_start(&self, payload: Bytes) -> Result<Bytes, Box<dyn Error>> {
        if let Some(account_len) = payload.get(0) {
            let account_len = *account_len as usize;

            if account_len > payload.len() - 1 - 96 {
                return Err("invalid format".into());
            }

            let account = &payload[1..account_len + 1];
            tracing::info!(account = std::str::from_utf8(account)?);

            let client_start = &payload[account_len + 1..];

            let txn = WriteTransaction::new(self.env.clone())?;

            let message = {
                let mut access = txn.access();

                let account_record: &[u8] = access.get(&self.account_db, account)?;

                use chacha20poly1305::aead::KeyInit;
                let cipher = XChaCha20Poly1305::new(&self.storage_encryption_key.into());

                let nonce = XNonce::from_slice(&account_record[144..168]);
                let serialized_opaque = match cipher.decrypt(nonce, &account_record[0..144]) {
                    Ok(v) => v,
                    Err(err) => return Err(err.to_string().into()),
                };

                let opaque =
                    match ServerSetup::<DefaultCipherSuite>::deserialize(&serialized_opaque) {
                        Ok(o) => o,
                        Err(e) => return Err(e.to_string().into()),
                    };

                let (state, message) = crate::login::server_start(
                    &opaque,
                    &account,
                    &account_record[228..420],
                    client_start,
                )?;

                access.put(&self.auth_db, account, &state[..], put::Flags::empty())?;

                message
            };

            txn.commit()?;

            return Ok(message);
        }

        Err("invalid payload of size 0".into())
    }

    /// (account, client_finish)
    #[instrument(skip(self, payload, check_mfa), err)]
    pub fn login_finish(
        &self,
        payload: Bytes,
        check_mfa: bool,
    ) -> Result<(Bytes, [u8; 32], Option<Bytes>), Box<dyn Error>> {
        if let Some(account_len) = payload.get(0) {
            let account_len = *account_len as usize;

            if account_len > payload.len() - 2 {
                return Err("invalid format".into());
            }

            let account = &payload[1..account_len + 1];
            tracing::info!(account = std::str::from_utf8(&account)?);

            let payload_len = payload.len();

            if payload_len != account_len + 1 + 32 + 16 + 24 + 64
                && payload_len != account_len + 1 + 32 + 32 + 16 + 24 + 64
            {
                return Err("invalid format".into());
            }

            let encrypted_mfa_code = &payload[account_len + 1..payload_len - 24 - 64];
            let mfa_code_nonce = &payload[payload_len - 24 - 64..payload_len - 64];
            let client_finish = &payload[payload_len - 64..];

            let txn = WriteTransaction::new(self.env.clone())?;

            let (encrypted_refresh_token, key, verifier) = {
                let mut access = txn.access();

                let account_record: &[u8] = access.get(&self.account_db, &account[..])?;

                let cipher = {
                    use chacha20poly1305::aead::KeyInit;
                    XChaCha20Poly1305::new(&self.storage_encryption_key.into())
                };

                let nonce = XNonce::from_slice(&account_record[204..228]);
                let mfa_secret = match cipher.decrypt(nonce, &account_record[168..204]) {
                    Ok(v) => v,
                    Err(err) => return Err(err.to_string().into()),
                };

                let mfa_hash = if check_mfa {
                    let mfa_code = TOTP::new(
                        self.totp_alg,
                        6,
                        1,
                        30,
                        Secret::Raw(mfa_secret).to_bytes().unwrap(),
                        Some(self.domain.clone()),
                        std::str::from_utf8(&account)?.to_string(),
                    )?
                    .generate_current()?;

                    let mut mfa_input = self.domain.as_bytes().to_vec();
                    mfa_input.extend_from_slice(&account);
                    mfa_input.extend_from_slice(mfa_code.as_bytes());

                    match &self.config.client_hash {
                        ClientPasswordHash::Sha256 => {
                            let mut hasher = Sha256::new();
                            hasher.update(&mfa_input);
                            hasher.finalize().to_vec()
                        }
                    }
                } else {
                    vec![0u8; 32]
                };

                let server_start: &[u8] = access.get(&self.auth_db, &account[..])?;

                let (encrypted_refresh_token, key, verifier) = crate::login::server_finish(
                    &self,
                    &account[..],
                    &mfa_hash[..],
                    encrypted_mfa_code,
                    mfa_code_nonce,
                    &client_finish,
                    &server_start,
                )?;

                access.del_key(&self.auth_db, &account[..])?;

                (encrypted_refresh_token, key, verifier)
            };

            txn.commit()?;
            return Ok((encrypted_refresh_token, key, verifier));
        };

        Err("invalid payload size 0".into())
    }

    #[instrument(skip(self, payload), err)]
    pub fn reset_password_login_start(&self, payload: Bytes) -> Result<Bytes, Box<dyn Error>> {
        self.login_start(payload)
    }

    #[instrument(skip(self, payload), err)]
    pub fn reset_password_login_finish(&self, payload: Bytes) -> Result<Bytes, Box<dyn Error>> {
        let (_, key, verifier) = self.login_finish(payload.clone(), true)?;

        let account_len = (*payload.get(0).unwrap()) as usize;
        let account_str = std::str::from_utf8(&payload[1..account_len + 1])?;

        let mut reset_password_claims =
            flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
        let mut reset_password_claims_vec = reset_password_claims.start_vector();

        let token_uuid = uuid::Uuid::now_v7();
        let token_uuid_bytes = token_uuid.as_bytes();

        reset_password_claims_vec.push(&token_uuid_bytes[..]);
        reset_password_claims_vec.push(self.domain.as_str());
        reset_password_claims_vec.push(account_str);

        if let Some(verifier) = verifier {
            reset_password_claims_vec.push(&verifier[..]);
        }

        reset_password_claims_vec.end_vector();

        let password_reset_token = generate_hmac(
            reset_password_claims.view(),
            60 * 15,
            // todo: use a different key
            self.token_hmac_key,
        )?;

        use chacha20poly1305::aead::KeyInit;

        let cipher = XChaCha20Poly1305::new(&key.into());
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
        let mut encrypted_password_reset_token = cipher
            .encrypt(&nonce, password_reset_token.as_ref())
            .unwrap();

        encrypted_password_reset_token.extend_from_slice(&nonce);

        Ok(Bytes::copy_from_slice(&encrypted_password_reset_token))
    }

    #[instrument(skip(self, payload, token), err)]
    pub fn reset_password_registration_start(
        &self,
        payload: Bytes,
        token: &[u8],
    ) -> Result<Bytes, Box<dyn Error>> {
        let account_str = self.verify_password_reset_token(token)?;
        self.registration_start(payload, Some(account_str))
    }

    #[instrument(skip(self, payload), err)]
    pub fn reset_password_registration_finish(
        &self,
        payload: Bytes,
        token: &[u8],
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        let account_str = self.verify_password_reset_token(token)?;
        let (_, account) = self.registration_finish(payload, Some(account_str))?;

        Ok(account)
    }

    #[instrument(skip(self, payload), err)]
    pub fn forgot_password_start(&self, mut payload: Bytes) -> Result<Bytes, Box<dyn Error>> {
        let payload_len = payload.len();
        if payload_len < 12 {
            return Err("invalid payload".into());
        }

        let recovery_code = payload.split_off(payload_len - 11);

        let account_len = (*payload.get(0).unwrap()) as usize;
        if account_len > payload.len() - 1 {
            return Err("invalid format".into());
        }

        let account = Bytes::copy_from_slice(&payload[1..account_len + 1]);
        let account_str = std::str::from_utf8(&account[..])?;

        let argon2 = Argon2::default();

        let txn = ReadTransaction::new(self.env.clone())?;

        let access = txn.access();
        let mut is_valid_recovery_code = false;

        let read_recovery_codes = access.get(&self.recovery_db, &account[..])?;
        let recovery_codes_root = flexbuffers::Reader::get_root(read_recovery_codes)?;

        for hashed_recovery_code in recovery_codes_root.as_vector().iter() {
            if let Ok(parsed_hash) = PasswordHash::new(hashed_recovery_code.as_str()) {
                if let Ok(_) = argon2.verify_password(&recovery_code[..], &parsed_hash) {
                    is_valid_recovery_code = true;
                    break;
                }
            }
        }

        if !is_valid_recovery_code {
            return Err("invalid recovery code".into());
        }

        self.registration_start(payload, Some(account_str))
    }

    #[instrument(skip(self, payload), err)]
    pub fn forgot_password_finish(&self, mut payload: Bytes) -> Result<(), Box<dyn Error>> {
        let payload_len = payload.len();
        if payload_len < 12 {
            return Err("invalid payload".into());
        }

        let recovery_code = payload.split_off(payload_len - 11);

        let account_len = (*payload.get(0).unwrap()) as usize;
        if account_len > payload.len() - 1 {
            return Err("invalid format".into());
        }

        let account = Bytes::copy_from_slice(&payload[1..account_len + 1]);
        let account_str = std::str::from_utf8(&account[..])?;

        let argon2 = Argon2::default();

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();
            let mut is_valid_recovery_code = false;

            let read_recovery_codes = access.get(&self.recovery_db, &account[..])?;
            let recovery_codes_root = flexbuffers::Reader::get_root(read_recovery_codes)?;

            let mut write_recovery_codes =
                flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
            let mut write_recovery_codes_vec = write_recovery_codes.start_vector();

            for hashed_recovery_code in recovery_codes_root.as_vector().iter() {
                if let Ok(parsed_hash) = PasswordHash::new(hashed_recovery_code.as_str()) {
                    if !is_valid_recovery_code {
                        if let Ok(_) = argon2.verify_password(&recovery_code[..], &parsed_hash) {
                            is_valid_recovery_code = true;
                        } else {
                            write_recovery_codes_vec.push(hashed_recovery_code.as_str());
                        }
                    } else {
                        write_recovery_codes_vec.push(hashed_recovery_code.as_str());
                    }
                }
            }

            write_recovery_codes_vec.end_vector();

            if is_valid_recovery_code {
                access.put(
                    &self.recovery_db,
                    &account[..],
                    write_recovery_codes.view(),
                    put::Flags::empty(),
                )?;
            } else {
                return Err("invalid recovery code".into());
            }
        }

        txn.commit()?;

        self.registration_finish(payload, Some(account_str))?;

        Ok(())
    }

    #[instrument(skip(self, payload), err)]
    pub fn reset_totp_mfa_start(&self, payload: Bytes) -> Result<Bytes, Box<dyn Error>> {
        self.login_start(payload)
    }

    #[instrument(skip(self, payload), err)]
    pub fn reset_totp_mfa_finish(&self, payload: Bytes) -> Result<Bytes, Box<dyn Error>> {
        use chacha20poly1305::aead::KeyInit;

        let (_, key, _) = self.login_finish(payload.clone(), true)?;

        let account_len = (*payload.get(0).unwrap()) as usize;
        let account = &payload[1..account_len + 1];

        let txn = WriteTransaction::new(self.env.clone())?;

        let mfa_secret = {
            let mut access = txn.access();

            let mfa_secret = Secret::generate_secret().to_bytes()?;

            let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
            let cipher = XChaCha20Poly1305::new(&self.storage_encryption_key.into());

            let mut encrypted_mfa_secret = match cipher.encrypt(&nonce, mfa_secret.as_ref()) {
                Ok(v) => v,
                Err(err) => return Err(err.to_string().into()),
            };
            encrypted_mfa_secret.extend_from_slice(&nonce);

            let account_record: &[u8] = access.get(&self.account_db, account)?;
            let mut account_record = account_record.to_vec();

            account_record.splice(168..228, encrypted_mfa_secret);

            access.put(
                &self.account_db,
                account,
                &account_record,
                put::Flags::empty(),
            )?;

            mfa_secret
        };

        txn.commit()?;

        let cipher = XChaCha20Poly1305::new(&key.into());
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
        let mut encrypted_mfa_secret = cipher.encrypt(&nonce, mfa_secret.as_ref()).unwrap();

        encrypted_mfa_secret.extend_from_slice(&nonce);

        Ok(Bytes::copy_from_slice(&encrypted_mfa_secret))
    }

    #[instrument(skip(self, payload), err)]
    pub fn lost_totp_mfa_start(&self, mut payload: Bytes) -> Result<Bytes, Box<dyn Error>> {
        let payload_len = payload.len();
        if payload_len < 12 {
            return Err("invalid payload".into());
        }

        let recovery_code = payload.split_off(payload_len - 11);

        let server_message = self.login_start(payload.clone())?;

        let account_len = (*payload.get(0).unwrap()) as usize;
        let account = &payload[1..account_len + 1];

        let argon2 = Argon2::default();

        let txn = ReadTransaction::new(self.env.clone())?;

        let access = txn.access();
        let mut is_valid_recovery_code = false;

        let read_recovery_codes = access.get(&self.recovery_db, &account[..])?;
        let recovery_codes_root = flexbuffers::Reader::get_root(read_recovery_codes)?;

        for hashed_recovery_code in recovery_codes_root.as_vector().iter() {
            if let Ok(parsed_hash) = PasswordHash::new(hashed_recovery_code.as_str()) {
                if let Ok(_) = argon2.verify_password(&recovery_code[..], &parsed_hash) {
                    is_valid_recovery_code = true;
                    break;
                }
            }
        }

        if !is_valid_recovery_code {
            return Err("invalid recovery code".into());
        }

        Ok(server_message)
    }

    #[instrument(skip(self, payload), err)]
    pub fn lost_totp_mfa_finish(&self, mut payload: Bytes) -> Result<Bytes, Box<dyn Error>> {
        use chacha20poly1305::aead::KeyInit;

        let payload_len = payload.len();
        if payload_len < 12 {
            return Err("invalid payload".into());
        }

        let recovery_code = payload.split_off(payload_len - 11);

        let (_, key, _) = self.login_finish(payload.clone(), false)?;

        let account_len = (*payload.get(0).unwrap()) as usize;
        let account = &payload[1..account_len + 1];

        let argon2 = Argon2::default();

        let txn = WriteTransaction::new(self.env.clone())?;

        let mfa_secret = {
            let mut access = txn.access();
            let mut is_valid_recovery_code = false;

            let read_recovery_codes = access.get(&self.recovery_db, account)?;
            let recovery_codes_root = flexbuffers::Reader::get_root(read_recovery_codes)?;

            let mut write_recovery_codes =
                flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
            let mut write_recovery_codes_vec = write_recovery_codes.start_vector();

            for hashed_recovery_code in recovery_codes_root.as_vector().iter() {
                if let Ok(parsed_hash) = PasswordHash::new(hashed_recovery_code.as_str()) {
                    if !is_valid_recovery_code {
                        if let Ok(_) = argon2.verify_password(&recovery_code[..], &parsed_hash) {
                            is_valid_recovery_code = true;
                        } else {
                            write_recovery_codes_vec.push(hashed_recovery_code.as_str());
                        }
                    } else {
                        write_recovery_codes_vec.push(hashed_recovery_code.as_str());
                    }
                }
            }

            write_recovery_codes_vec.end_vector();

            if is_valid_recovery_code {
                access.put(
                    &self.recovery_db,
                    account,
                    write_recovery_codes.view(),
                    put::Flags::empty(),
                )?;

                let mfa_secret = Secret::generate_secret().to_bytes()?;

                let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
                let cipher = XChaCha20Poly1305::new(&self.storage_encryption_key.into());

                let mut encrypted_mfa_secret = match cipher.encrypt(&nonce, mfa_secret.as_ref()) {
                    Ok(v) => v,
                    Err(err) => return Err(err.to_string().into()),
                };
                encrypted_mfa_secret.extend_from_slice(&nonce);

                let account_record: &[u8] = access.get(&self.account_db, account)?;
                let mut account_record = account_record.to_vec();

                account_record.splice(168..228, encrypted_mfa_secret);

                access.put(
                    &self.account_db,
                    account,
                    &account_record,
                    put::Flags::empty(),
                )?;

                mfa_secret
            } else {
                return Err("invalid recovery code".into());
            }
        };

        txn.commit()?;

        let cipher = XChaCha20Poly1305::new(&key.into());
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
        let mut encrypted_mfa_secret = cipher.encrypt(&nonce, mfa_secret.as_ref()).unwrap();

        encrypted_mfa_secret.extend_from_slice(&nonce);

        Ok(Bytes::copy_from_slice(&encrypted_mfa_secret))
    }

    #[instrument(skip(self, payload), err)]
    pub fn reset_recovery_codes_start(&self, payload: Bytes) -> Result<Bytes, Box<dyn Error>> {
        self.login_start(payload)
    }

    #[instrument(skip(self, payload), err)]
    pub fn reset_recovery_codes_finish(&self, payload: Bytes) -> Result<Bytes, Box<dyn Error>> {
        let (_, _key, _) = self.login_finish(payload.clone(), true)?;

        // todo

        // ?? generate new and replace existing recovery codes + encrypt send codes with `key`

        Ok(Bytes::new())
    }

    #[instrument(skip(self, payload), err)]
    pub fn delete_account_start(&self, payload: Bytes) -> Result<Bytes, Box<dyn Error>> {
        self.login_start(payload)
    }

    #[instrument(skip(self, payload), err)]
    pub fn delete_account_finish(&self, payload: Bytes) -> Result<(), Box<dyn Error>> {
        self.login_finish(payload.clone(), true)?;

        let account_len = (*payload.get(0).unwrap()) as usize;
        let account = &payload[1..account_len + 1];

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();
            access.del_key(&self.account_db, account)?;
        }

        txn.commit()?;

        Ok(())
    }

    /// returns flexbuffer that is a vector of account.claim_field.claim_field...
    #[instrument(skip(self), err)]
    pub fn list_accounts(&self) -> Result<Bytes, Box<dyn Error>> {
        let txn = ReadTransaction::new(self.env.clone())?;

        let access = txn.access();
        let mut cursor = txn.cursor(self.account_db.clone())?;

        let (first_account, first_user) = cursor.first::<[u8], [u8]>(&access)?;

        let mut builder = flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
        let mut builder_vec = builder.start_vector();

        let mut first_user_vec = builder_vec.start_vector();

        first_user_vec.push(first_account);

        if first_user.len() > 420 {
            let claims_reader = flexbuffers::Reader::get_root(&first_user[420..])?;

            for claims_field in &self.config.access_token.claims {
                claims_field.kind.copy_to(
                    &claims_reader.as_vector().idx(claims_field.idx as usize),
                    &mut first_user_vec,
                )?;
            }
        }

        first_user_vec.end_vector();

        while let Ok((account, user)) = cursor.next::<[u8], [u8]>(&access) {
            let mut user_vec = builder_vec.start_vector();

            user_vec.push(account);

            if user.len() > 420 {
                let claims_reader = flexbuffers::Reader::get_root(&user[420..])?;

                for claims_field in &self.config.access_token.claims {
                    claims_field.kind.copy_to(
                        &claims_reader.as_vector().idx(claims_field.idx as usize),
                        &mut user_vec,
                    )?;
                }
            }

            user_vec.end_vector();
        }

        builder_vec.end_vector();

        Ok(Bytes::copy_from_slice(builder.view()))
    }

    #[instrument(skip(self, claims, account), err)]
    pub fn set_claims(&self, account: &[u8], claims: &[u8]) -> Result<(), Box<dyn Error>> {
        let str_account = std::str::from_utf8(account)?;

        let claims_root = flexbuffers::Reader::get_root(claims)?;

        let mut claims_builder = flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
        let mut dest = claims_builder.start_vector();

        let system_claims_gap = dest.start_vector();
        system_claims_gap.end_vector();

        for claim in &self.config.access_token.claims {
            let src = claims_root.as_vector().idx(claim.idx as usize);

            claim.kind.copy_to(&src, &mut dest)?;
        }

        dest.end_vector();

        // use the account to write this to the claims
        let txn = WriteTransaction::new(self.env.clone())?;
        {
            let mut access = txn.access();
            let account_record: &[u8] = access.get(&self.account_db, &account[..])?;
            let mut account_record = account_record.to_vec();

            if account_record.len() > 420 {
                account_record.truncate(420);
            }

            account_record.extend_from_slice(claims_builder.view());

            access.put(
                &self.account_db,
                &account[..],
                &account_record[..],
                put::Flags::empty(),
            )?;
        }

        txn.commit()?;

        tracing::info!(account = str_account);

        Ok(())
    }

    #[instrument(skip(self, access_token), err)]
    pub fn invite_get(&self, access_token: Bytes) -> Result<Bytes, Box<dyn Error>> {
        if let Some(invite_config) = &self.config.invite {
            let (account, _) = self.verify_access_token(&access_token)?;

            let mut invite_claims =
                flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
            let mut invite_claims_vec = invite_claims.start_vector();

            let token_uuid = uuid::Uuid::now_v7();
            let token_uuid_bytes = token_uuid.as_bytes();

            tracing::info!(account = account, token = token_uuid.to_string());

            invite_claims_vec.push(&token_uuid_bytes[..]);
            invite_claims_vec.push(self.domain.as_str());
            invite_claims_vec.push(account);

            invite_claims_vec.end_vector();

            match &invite_config.mode {
                InviteMode::Viral => {
                    let invite_token = crate::token::generate_hmac(
                        invite_claims.view(),
                        invite_config.lifetime,
                        // todo: use different key
                        self.token_hmac_key,
                    )?;

                    let txn = WriteTransaction::new(self.env.clone())?;
                    {
                        let mut access = txn.access();
                        access.put(
                            &self.invite_db,
                            &token_uuid_bytes[..],
                            &[] as &[u8],
                            put::Flags::empty(),
                        )?;
                    }

                    txn.commit()?;

                    Ok(invite_token)
                }
            }
        } else {
            Err("no invite config".into())
        }
    }

    #[instrument(skip(self, invite_token) err)]
    pub fn invite_check(&self, invite_token: &[u8]) -> Result<(), Box<dyn Error>> {
        if let Some(invite_config) = &self.config.invite {
            let claims = crate::token::verify_hmac(
                &invite_token,
                // todo: use different key
                self.token_hmac_key,
            )?;

            let claims_root = flexbuffers::Reader::get_root(claims)?;
            let invite_claims = claims_root.as_vector();

            let token_uuid_bytes =
                invite_claims
                    .idx(0)
                    .as_vector()
                    .iter()
                    .fold([0u8; 16], |mut acc, v| {
                        let pos = acc[15];

                        if pos != 15 {
                            acc[pos as usize] = v.as_u8();
                            acc[15] += 1
                        } else {
                            acc[15] = v.as_u8();
                        }

                        acc
                    });

            let claims_uuid_str = Uuid::from_bytes(token_uuid_bytes).to_string();
            let claims_domain = invite_claims.idx(1).as_str();
            let claims_account = invite_claims.idx(2).as_str();

            if claims_domain == self.domain {
                match invite_config.mode {
                    InviteMode::Viral => {
                        let txn = WriteTransaction::new(self.env.clone())?;
                        {
                            let mut access = txn.access();

                            if access
                                .get::<[u8], [u8]>(&self.invite_db, &token_uuid_bytes[..])
                                .is_err()
                            {
                                return Err("token id does not exist".into());
                            }

                            access.del_key(&self.invite_db, &token_uuid_bytes[..])?;
                        }

                        txn.commit()?;
                    }
                }

                tracing::info!(account = claims_account, token = claims_uuid_str,);
            } else {
                return Err(format!(
                    "domain {} does not match for user {} with token {}",
                    claims_domain, claims_account, claims_uuid_str
                )
                .into());
            }

            Ok(())
        } else {
            Err("no invite config".into())
        }
    }

    #[instrument(skip(self, refresh_token), err)]
    pub fn access_get(&self, refresh_token: Bytes) -> Result<Bytes, Box<dyn Error>> {
        let (account, client_verifying_key) = self.verify_refresh_token(&refresh_token[..])?;

        let mut claims_builder = flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
        let mut dest = claims_builder.start_vector();

        let txn = ReadTransaction::new(self.env.clone())?;
        let access = txn.access();

        let account_record: &[u8] = access.get(&self.account_db, account.as_bytes())?;

        let user_claims = flexbuffers::Reader::get_root(&account_record[420..])?.as_vector();

        let mut system_claims = dest.start_vector();

        let token_id = Uuid::new_v4();

        system_claims.push(&token_id.as_bytes()[..]);
        system_claims.push(self.domain.as_str());
        system_claims.push(account);

        if let Some(client_verifying_key) = client_verifying_key {
            system_claims.push(&client_verifying_key[..]);
        }

        system_claims.end_vector();

        for claim in &self.config.access_token.claims {
            let src = user_claims.idx(claim.idx as usize);
            claim.kind.copy_to(&src, &mut dest)?;
        }

        dest.end_vector();

        let access_token = crate::token::generate_hmac(
            claims_builder.view(),
            self.config.access_token.lifetime,
            self.token_hmac_key,
        )?;

        tracing::info!(token = token_id.to_string(), "generated");
        Ok(access_token)
    }

    /// returns payload as bytes
    #[instrument(skip(self, token), err)]
    pub fn verify_access_token<'a>(
        &self,
        token: &'a [u8],
    ) -> Result<(&'a str, VectorReader<&'a [u8]>), Box<dyn Error>> {
        let claims: &'a [u8] = crate::token::extract_hmac_no_check(token)?;

        let claims_vec = match flexbuffers::Reader::get_root(
            &claims[..claims.len().checked_sub(4 + 64).unwrap_or(claims.len())],
        ) {
            Ok(v) => v.as_vector(),
            Err(_) => flexbuffers::Reader::get_root(claims)?.as_vector(),
        };

        let system_claims = claims_vec.idx(0).as_vector();

        let token_uuid_bytes =
            system_claims
                .idx(0)
                .as_vector()
                .iter()
                .fold([0u8; 16], |mut acc, v| {
                    let pos = acc[15];

                    if pos != 15 {
                        acc[pos as usize] = v.as_u8();
                        acc[15] += 1
                    } else {
                        acc[15] = v.as_u8();
                    }

                    acc
                });

        let claims_uuid_str = Uuid::from_bytes(token_uuid_bytes).to_string();
        let claims_domain = system_claims.idx(1).as_str();
        let claims_account = system_claims.idx(2).as_str();

        if claims_domain == self.domain {
            let claims_verifier = system_claims.idx(3).as_vector();

            if claims_verifier.len() > 0 {
                let verifying_key_bytes = claims_verifier.iter().fold([0u8; 32], |mut acc, v| {
                    let pos = acc[31];

                    if pos != 31 {
                        acc[pos as usize] = v.as_u8();
                        acc[31] += 1
                    } else {
                        acc[31] = v.as_u8();
                    }

                    acc
                });

                crate::token::verify_client_signature(&token, verifying_key_bytes)?;
                crate::token::verify_hmac(&token[..token.len() - (4 + 64)], self.token_hmac_key)?;
            } else {
                crate::token::verify_hmac(token, self.token_hmac_key)?;
            }

            tracing::info!(
                account = claims_account,
                token = claims_uuid_str,
                "verified"
            );

            Ok((claims_account, claims_vec))
        } else {
            return Err(format!(
                "domain {} does not match for user {} with token {}",
                claims_domain, claims_account, claims_uuid_str
            )
            .into());
        }
    }

    #[inline(always)]
    #[instrument(skip(self, account, verifier_claim), err)]
    pub(crate) fn generate_refresh_token(
        &self,
        account: &[u8],
        verifier_claim: Option<&[u8]>,
    ) -> Result<Bytes, Box<dyn Error>> {
        let str_account = std::str::from_utf8(account)?;

        let mut claims_builder = flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
        let mut system_claims = claims_builder.start_vector();

        let token_id = Uuid::new_v4();

        system_claims.push(&token_id.as_bytes()[..]);
        system_claims.push(self.domain.as_str());
        system_claims.push(str_account);

        if let Some(verifier_claim) = verifier_claim {
            system_claims.push(verifier_claim);
        }

        system_claims.end_vector();

        let refresh_token = crate::token::generate_signed(
            claims_builder.view(),
            self.config.refresh_token.lifetime,
            self.token_signing_key,
        )?;

        tracing::info!(token = token_id.to_string(), "generated");

        Ok(refresh_token)
    }

    /// returns account as bytes
    #[inline(always)]
    #[instrument(skip(self, token), err)]
    fn verify_refresh_token<'a>(
        &self,
        token: &'a [u8],
    ) -> Result<(&'a str, Option<[u8; 32]>), Box<dyn Error>> {
        let claims = extract_signed_no_check(token)?;
        let claims_vec = match flexbuffers::Reader::get_root(
            &claims[..claims.len().checked_sub(4 + 64).unwrap_or(claims.len())],
        ) {
            Ok(v) => v.as_vector(),
            Err(_) => flexbuffers::Reader::get_root(claims)?.as_vector(),
        };

        let token_uuid_bytes =
            claims_vec
                .idx(0)
                .as_vector()
                .iter()
                .fold([0u8; 16], |mut acc, v| {
                    let pos = acc[15];

                    if pos != 15 {
                        acc[pos as usize] = v.as_u8();
                        acc[15] += 1
                    } else {
                        acc[15] = v.as_u8();
                    }

                    acc
                });

        let claims_uuid_str = Uuid::from_bytes(token_uuid_bytes).to_string();
        let claims_domain = claims_vec.idx(1).as_str();
        let claims_account = claims_vec.idx(2).as_str();

        let claims_verifier = claims_vec.idx(3).as_vector();

        let mut client_verifying_key = None;

        if claims_verifier.len() > 0 {
            let verifying_key_bytes = claims_verifier.iter().fold([0u8; 32], |mut acc, v| {
                let pos = acc[31];

                if pos != 31 {
                    acc[pos as usize] = v.as_u8();
                    acc[31] += 1
                } else {
                    acc[31] = v.as_u8();
                }

                acc
            });

            client_verifying_key = Some(verifying_key_bytes);

            crate::token::verify_client_signature(token, verifying_key_bytes)?;

            // todo: use verifying key based on claims_domain (for 3rd party access)
            crate::token::verify_signed(
                &token[..token.len() - (4 + 64)],
                self.token_verifying_key,
            )?;
        } else {
            // todo: use verifying key based on claims_domain (for 3rd party access)
            crate::token::verify_signed(token, self.token_verifying_key)?;
        }

        tracing::info!(
            domain = claims_domain,
            account = claims_account,
            token = claims_uuid_str,
            "verified"
        );

        Ok((claims_account, client_verifying_key))
    }

    #[instrument(skip(self, token) err)]
    pub fn verify_password_reset_token<'a>(
        &self,
        token: &'a [u8],
    ) -> Result<&'a str, Box<dyn Error>> {
        let claims: &'a [u8] = crate::token::extract_hmac_no_check(token)?;

        let claims_vec = match flexbuffers::Reader::get_root(
            &claims[..claims.len().checked_sub(4 + 64).unwrap_or(claims.len())],
        ) {
            Ok(v) => v.as_vector(),
            Err(_) => flexbuffers::Reader::get_root(claims)?.as_vector(),
        };

        let token_uuid_bytes =
            claims_vec
                .idx(0)
                .as_vector()
                .iter()
                .fold([0u8; 16], |mut acc, v| {
                    let pos = acc[15];

                    if pos != 15 {
                        acc[pos as usize] = v.as_u8();
                        acc[15] += 1
                    } else {
                        acc[15] = v.as_u8();
                    }

                    acc
                });

        let claims_uuid_str = Uuid::from_bytes(token_uuid_bytes).to_string();
        let claims_domain = claims_vec.idx(1).as_str();
        let claims_account = claims_vec.idx(2).as_str();

        if claims_domain == self.domain {
            let claims_verifier = claims_vec.idx(3).as_vector();

            if claims_verifier.len() > 0 {
                let verifying_key_bytes = claims_verifier.iter().fold([0u8; 32], |mut acc, v| {
                    let pos = acc[31];

                    if pos != 31 {
                        acc[pos as usize] = v.as_u8();
                        acc[31] += 1
                    } else {
                        acc[31] = v.as_u8();
                    }

                    acc
                });

                crate::token::verify_client_signature(&token, verifying_key_bytes)?;
                crate::token::verify_hmac(
                    &token[..token.len() - (4 + 64)],
                    // todo: use different key
                    self.token_hmac_key,
                )?;
            } else {
                crate::token::verify_hmac(
                    token,
                    // todo: use different key
                    self.token_hmac_key,
                )?;
            }

            tracing::info!(
                account = claims_account,
                token = claims_uuid_str,
                "verified"
            );

            Ok(claims_account)
        } else {
            return Err(format!(
                "domain {} does not match for user {} with token {}",
                claims_domain, claims_account, claims_uuid_str
            )
            .into());
        }
    }
}
