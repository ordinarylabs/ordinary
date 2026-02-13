// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use chacha20poly1305::aead::{Aead, OsRng};
use chacha20poly1305::{AeadCore, KeyInit, XChaCha20Poly1305, XNonce};
use saferlmdb::{
    self as lmdb, Database, DatabaseOptions, Environment, ReadTransaction, WriteTransaction, put,
};
use std::error::Error;
use std::sync::Arc;
use tracing::instrument;

pub struct SecretsStore {
    env: Arc<Environment>,

    /// stores application secrets.
    secrets_db: Arc<Database<'static>>,

    encryption_key: [u8; 32],
}

impl SecretsStore {
    pub fn new(env: &Arc<Environment>, encryption_key: [u8; 32]) -> Result<Self, Box<dyn Error>> {
        let secrets_db = Arc::new(Database::open(
            env.clone(),
            Some("secrets"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        Ok(Self {
            env: env.clone(),
            secrets_db,
            encryption_key,
        })
    }

    /// Stores a secret for the application.
    #[instrument(skip(self, name, value), err)]
    pub fn store_secret(&self, name: &str, value: &str) -> Result<(), Box<dyn Error>> {
        tracing::info!(name);

        let cipher = XChaCha20Poly1305::new(&self.encryption_key.into());
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();

            match cipher.encrypt(&nonce, value.as_bytes()) {
                Ok(mut encrypted) => {
                    encrypted.extend_from_slice(&nonce);
                    access.put(
                        &self.secrets_db,
                        name.as_bytes(),
                        &encrypted,
                        &put::Flags::empty(),
                    )?;
                }
                Err(err) => {
                    return Err(err.to_string().into());
                }
            }
        }

        txn.commit()?;

        Ok(())
    }

    /// Retrieves a secret for the application.
    #[instrument(skip(self, name), err)]
    pub fn retrieve_secret(&self, name: &str) -> Result<String, Box<dyn Error>> {
        tracing::info!(name);

        let cipher = XChaCha20Poly1305::new(&self.encryption_key.into());

        let txn = ReadTransaction::new(self.env.clone())?;
        let access = txn.access();

        let result = access.get::<[u8], [u8]>(&self.secrets_db, name.as_bytes())?;

        let ciphertext_len = result.len() - 24;

        match cipher.decrypt(
            XNonce::from_slice(&result[ciphertext_len..]),
            &result[..ciphertext_len],
        ) {
            Ok(plaintext) => Ok(String::from(std::str::from_utf8(&plaintext)?)),
            Err(err) => Err(err.to_string().into()),
        }
    }
}
