use std::collections::BTreeMap;
use std::sync::Arc;

use bytes::{BufMut, Bytes, BytesMut};
use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, AeadCore, KeyInit},
};
use parking_lot::Mutex;
use x25519_dalek::{EphemeralSecret, PublicKey, StaticSecret};

use saferlmdb::{
    self as lmdb, ConstAccessor, Database, DatabaseOptions, Environment, ReadTransaction,
    WriteAccessor, WriteTransaction, put,
};

use argon2::Argon2;
use opaque_ke::ciphersuite::CipherSuite;

pub use opaque_ke::ServerSetup;
pub use rand::rngs::OsRng;
use uuid::Uuid;

pub mod login;
pub mod registration;
pub mod token;

use totp_rs::{Algorithm, Secret, TOTP};

pub struct DefaultCipherSuite;

impl CipherSuite for DefaultCipherSuite {
    type OprfCs = opaque_ke::Ristretto255;
    type KeGroup = opaque_ke::Ristretto255;
    type KeyExchange = opaque_ke::key_exchange::tripledh::TripleDh;

    type Ksf = Argon2<'static>;
}

pub const MAX_USERNAME_LEN: u8 = 255;

pub struct AuthConfig {
    // todo: make these private
    pub name: String,
    pub storage_key: [u8; 32],
    pub token_hmac_key: &'static [u8],
}

pub struct Auth {
    config: AuthConfig,

    /// DB env
    env: Arc<Environment>,

    /// username -> user_uuid.encrypted_mfa_secret.password_file
    /// [u8..255] -> [u8; 16],[u8; 20][u8; 16][u8; 24],[u8; 192]
    user_db: Arc<Database<'static>>,

    /// (object_uuid | user_uuid).group_id.action -> []
    /// is DUPSORT, and DUPFIXED
    group_db: Arc<Database<'static>>,

    /// user_uuid -> state
    auth_state: Arc<Mutex<BTreeMap<[u8; 16], Vec<u8>>>>,

    opaque: ServerSetup<DefaultCipherSuite>,
}

impl Auth {
    pub fn new(
        env: Arc<Environment>,
        opaque: ServerSetup<DefaultCipherSuite>,
        config: AuthConfig,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let auth_state = Arc::new(Mutex::new(BTreeMap::new()));

        let user_db = Arc::new(Database::open(
            env.clone(),
            Some("users"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        let group_db = Arc::new(Database::open(
            env.clone(),
            Some("group"),
            &DatabaseOptions::new(
                lmdb::db::Flags::DUPSORT | lmdb::db::Flags::DUPFIXED | lmdb::db::Flags::CREATE,
            ),
        )?);

        Ok(Self {
            config,

            env,
            opaque,
            auth_state,
            user_db,
            group_db,
        })
    }

    /// (username, client_start)
    pub fn registration_start(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        let username_len = payload[0];
        if username_len > payload.len() as u8 - 2 {
            return Err("invalid format".into());
        }

        let username = payload[1..(username_len as usize) + 1].to_vec();
        let client_start = payload[username_len as usize + 1..].to_vec();

        crate::registration::server_start(&self.opaque, &username, &client_start)
    }

    /// (username, public_key, client_finish)
    pub fn registration_finish(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        let username_len = payload[0];
        if username_len > payload.len() as u8 - 2 {
            return Err("invalid format".into());
        }

        let username = payload[1..(username_len as usize) + 1].to_vec();
        let public_key: [u8; 32] =
            payload[(username_len as usize) + 1..(username_len as usize) + 33].try_into()?;

        let client_finish = payload[username_len as usize + 33..].to_vec();

        let mut password_file = crate::registration::server_finish(&client_finish)?;

        let uuid = Uuid::new_v4();
        let user_uuid = uuid.as_bytes();

        let totp_mfa_secret = Secret::generate_secret().to_bytes()?;

        let cipher = XChaCha20Poly1305::new(&self.config.storage_key.into());
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);

        let mut encrypted_totp_mfa_secret =
            cipher.encrypt(&nonce, totp_mfa_secret.as_ref()).unwrap();
        encrypted_totp_mfa_secret.extend_from_slice(&nonce);

        password_file.splice(0..0, encrypted_totp_mfa_secret.iter().cloned());
        password_file.splice(0..0, user_uuid.iter().cloned());

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();

            access.put(
                &self.user_db,
                &username,
                &password_file,
                put::Flags::empty(),
            )?;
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

        let txn = ReadTransaction::new(self.env.clone())?;
        let access = txn.access();

        let user_record: &[u8] = access.get(&self.user_db.clone(), &username)?;

        let (state, message) =
            crate::login::server_start(&self.opaque, &username, &user_record[76..], &client_start)?;

        let user_uuid: [u8; 16] = user_record[0..16].try_into()?;
        drop(access);

        let mut auth_state = self.auth_state.lock();
        auth_state.insert(user_uuid, state);
        drop(auth_state);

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

        let txn = ReadTransaction::new(self.env.clone())?;
        let access = txn.access();

        let user_record: &[u8] = access.get(&self.user_db.clone(), &username)?;

        let cipher = XChaCha20Poly1305::new(&self.config.storage_key.into());

        let nonce = XNonce::from_slice(&user_record[52..76]);
        let mfa_secret = cipher.decrypt(nonce, &user_record[16..52]).unwrap();

        let mfa_code = TOTP::new(
            // !! choosing to be fine with SHA1 for now
            // !! because many of the major MFA authenticator
            // !! apps don't support SHA256 or SHA512
            Algorithm::SHA1,
            6,
            1,
            30,
            Secret::Raw(mfa_secret).to_bytes().unwrap(),
            Some(self.config.name.clone()),
            std::str::from_utf8(&username)?.to_string(),
        )?
        .generate_current()?;

        if mfa_code.as_bytes() != mfa_code_bytes {
            return Err("mfa codes do not match".into());
        }

        let user_uuid: [u8; 16] = user_record[0..16].try_into()?;
        drop(access);

        let mut auth_state = self.auth_state.lock();

        if let Some(server_start) = auth_state.get(&user_uuid) {
            let refresh_token = crate::login::server_finish(
                &user_uuid,
                &client_finish,
                &server_start,
                self.config.token_hmac_key,
            )?;
            auth_state.remove(&user_uuid);
            drop(auth_state);

            return Ok(refresh_token);
        }

        Ok(Bytes::new())
    }

    pub fn access_get(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        let with_group = match payload.len() {
            74 => true,
            58 => false,
            _ => return Err("invalid access token".into()),
        };

        let user_uuid = self.verify_token_without_group(0, &payload[..57])?;
        let action = payload[57];

        // todo: convert this to all be fixed 33 byte array creation/assignment

        if with_group {
            let mut group_check = Vec::with_capacity(33);
            group_check.extend_from_slice(&user_uuid[..]);

            let group_uuid: [u8; 16] = payload[58..74].try_into()?;

            group_check.extend_from_slice(&group_uuid[..]);
            group_check.push(action);

            let txn = ReadTransaction::new(self.env.clone())?;
            let access = txn.access();

            access.get::<[u8], [u8]>(&self.group_db.clone(), &group_check)?;

            self.gen_token_with_group(action, &user_uuid, &group_uuid)
        } else {
            self.gen_token_without_group(action, &user_uuid)
        }
    }

    pub fn group_create(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        let len = payload.len();

        if len < 57 {
            return Err("req does not include access token".into());
        }

        let user_uuid = self.verify_token_without_group(3, &payload[0..57])?;

        let uuid = Uuid::new_v4();
        let group_uuid = uuid.as_bytes();

        let mut rule: [u8; 33] = [0u8; 33];

        rule[0..16].copy_from_slice(&user_uuid[..]);
        rule[16..32].copy_from_slice(&group_uuid[..]);
        // read/write
        rule[32] = 0;

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();
            access.put::<[u8; 33], [u8]>(&self.group_db, &rule, &[], put::Flags::empty())?;
        }

        txn.commit()?;

        Ok(Bytes::copy_from_slice(group_uuid))
    }

    pub fn group_assign(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        let len = payload.len();

        if len < 73 {
            return Err("req does not include access token".into());
        }

        let (user_uuid, group_uuid) = self.verify_token_with_group(0, &payload[0..73])?;

        let mut check: [u8; 33] = [0u8; 33];

        check[0..16].copy_from_slice(&user_uuid[..]);
        check[16..32].copy_from_slice(&group_uuid[..]);
        check[32] = 0;

        let mut rule: [u8; 33] = [0u8; 33];

        rule[0..16].copy_from_slice(&payload[73..89]);
        rule[16..32].copy_from_slice(&group_uuid[..]);
        rule[32] = payload[89];

        let add_or_remove = payload[90];

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();

            access.get::<[u8; 33], [u8]>(&self.group_db.clone(), &check)?;

            if add_or_remove == 0 {
                access.put::<[u8; 33], [u8]>(&self.group_db, &rule, &[], put::Flags::empty())?;
            } else {
                access.del_key(&self.group_db, &rule)?;
            }
        }

        txn.commit()?;

        Ok(Bytes::new())
    }

    pub fn group_check_w(
        &self,
        access: &WriteAccessor<'_>,
        check: &[u8; 33],
    ) -> Result<(), Box<dyn std::error::Error>> {
        access.get::<[u8; 33], [u8]>(&self.group_db.clone(), check)?;
        Ok(())
    }

    pub fn group_check_c(
        &self,
        access: &ConstAccessor<'_>,
        check: &[u8; 33],
    ) -> Result<(), Box<dyn std::error::Error>> {
        access.get::<[u8; 33], [u8]>(&self.group_db.clone(), check)?;
        Ok(())
    }

    pub fn group_put_rule(
        &self,
        access: &mut WriteAccessor<'_>,
        rule: &[u8; 33],
    ) -> Result<(), Box<dyn std::error::Error>> {
        access.put::<[u8; 33], [u8]>(&self.group_db, rule, &[], put::Flags::empty())?;
        Ok(())
    }

    pub fn group_del_rule(
        &self,
        access: &mut WriteAccessor<'_>,
        rule: &[u8; 33],
    ) -> Result<(), Box<dyn std::error::Error>> {
        access.del_key(&self.group_db, rule)?;
        Ok(())
    }

    pub fn gen_token_with_group(
        &self,
        action: u8,
        user_uuid: &[u8; 16],
        group_uuid: &[u8; 16],
    ) -> Result<Bytes, Box<dyn std::error::Error>> {
        crate::token::gen_with_group(action, user_uuid, group_uuid, self.config.token_hmac_key)
    }

    pub fn verify_token_with_group(
        &self,
        action: u8,
        token: &[u8],
    ) -> Result<([u8; 16], [u8; 16]), Box<dyn std::error::Error>> {
        crate::token::verify_with_group(action, token, self.config.token_hmac_key)
    }

    pub fn gen_token_without_group(
        &self,
        action: u8,
        user_uuid: &[u8; 16],
    ) -> Result<Bytes, Box<dyn std::error::Error>> {
        crate::token::gen_without_group(action, user_uuid, self.config.token_hmac_key)
    }

    pub fn verify_token_without_group(
        &self,
        action: u8,
        token: &[u8],
    ) -> Result<[u8; 16], Box<dyn std::error::Error>> {
        crate::token::verify_without_group(action, token, self.config.token_hmac_key)
    }
}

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
        if username_len > MAX_USERNAME_LEN as usize {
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
        if username_len > MAX_USERNAME_LEN as usize {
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
    ) -> Result<(String, String), Box<dyn std::error::Error>> {
        let static_secret = StaticSecret::from(private_key);
        let public_key_bytes: [u8; 32] = response[60..92].try_into()?;
        let public_key = PublicKey::from(public_key_bytes);

        let shared_secret = static_secret.diffie_hellman(&public_key);

        let cipher = XChaCha20Poly1305::new(shared_secret.as_bytes().into());

        let nonce = XNonce::from_slice(&response[36..60]);
        let secret = cipher.decrypt(nonce, &response[0..36]).unwrap();

        let totp = TOTP::new(
            Algorithm::SHA1,
            6,
            1,
            30,
            Secret::Raw(secret.clone()).to_bytes()?,
            Some(app_name),
            username,
        )?;

        let mfa_code = totp.generate_current()?;
        let qr_code = totp.get_qr_base64()?;

        Ok((mfa_code, qr_code))
    }

    /// username_len.username.client_start
    /// (client_state, payload)
    pub fn login_start_req(
        username: &[u8],
        password: &[u8],
    ) -> Result<(Vec<u8>, Bytes), Box<dyn std::error::Error>> {
        let (client_state, client_start) = crate::login::client_start(password)?;

        let username_len = username.len();
        if username_len > MAX_USERNAME_LEN as usize {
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
        if username_len > MAX_USERNAME_LEN as usize {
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

    /// refresh_token.action?group
    pub fn access_get_req(
        refresh_token: &[u8],
        action: u8,
        group_uuid: Option<&[u8; 16]>,
    ) -> Result<Bytes, Box<dyn std::error::Error>> {
        let mut buf = BytesMut::with_capacity(if group_uuid.is_some() {
            57 + 1 + 16
        } else {
            57 + 1
        });

        buf.put(refresh_token);
        buf.put_u8(action);

        if let Some(group_uuid) = group_uuid {
            buf.put(&group_uuid[..]);
        }

        Ok(buf.into())
    }

    pub fn group_create_req(access_token: &[u8]) -> Result<Bytes, Box<dyn std::error::Error>> {
        Ok(Bytes::copy_from_slice(access_token))
    }

    pub fn group_create_res(res: Bytes) -> Result<[u8; 16], Box<dyn std::error::Error>> {
        let group_uuid: [u8; 16] = res[0..16].try_into()?;
        Ok(group_uuid)
    }

    pub fn group_assign_req(
        access_token: &[u8],
        uuid: &[u8; 16],
        permission: u8,
        add_or_remove: u8,
    ) -> Result<Bytes, Box<dyn std::error::Error>> {
        let mut buf = BytesMut::with_capacity(73 + 16 + 1 + 1);

        buf.put(access_token);
        buf.put(&uuid[..]);
        buf.put_u8(permission);
        buf.put_u8(add_or_remove);

        Ok(buf.into())
    }
}
