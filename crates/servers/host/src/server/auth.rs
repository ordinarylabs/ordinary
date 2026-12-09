// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::OrdinaryHostServerState;
use anyhow::bail;
use axum::http::{HeaderMap, StatusCode};
use ordinary_server_utils::get_bearer_token_as_bytes;
use saferlmdb::{Database, DatabaseOptions, Environment, ReadTransaction, WriteTransaction, put};
use std::sync::Arc;
use tracing::instrument;

pub struct AccountLockManager {
    env: Arc<Environment>,
    lock_db: Arc<Database<'static>>,
}

impl AccountLockManager {
    pub fn new(env: &Arc<Environment>) -> anyhow::Result<Self> {
        let lock_db = Arc::new(Database::open(
            env.clone(),
            Some("locked"),
            &DatabaseOptions::new(saferlmdb::db::Flags::CREATE),
        )?);

        Ok(Self {
            env: env.clone(),
            lock_db,
        })
    }

    pub fn lock_account(&self, account: &str) -> anyhow::Result<()> {
        if account == "root" {
            bail!("cannot lock the root account");
        }

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();
            access.put(
                &self.lock_db,
                account.as_bytes(),
                &[0u8],
                &put::Flags::empty(),
            )?;
        }

        txn.commit()?;
        Ok(())
    }

    pub fn unlock_account(&self, account: &str) -> anyhow::Result<()> {
        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();
            access.del_key(&self.lock_db, account.as_bytes())?;
        }

        txn.commit()?;

        Ok(())
    }

    #[instrument(name = "lock", skip_all)]
    pub fn is_locked(&self, account: &str) -> anyhow::Result<bool> {
        tracing::info!("checking");

        let txn = ReadTransaction::new(self.env.clone())?;
        let access = txn.access();

        let is_locked = access
            .get::<[u8], [u8]>(&self.lock_db, account.as_bytes())
            .is_ok();

        if is_locked {
            tracing::warn!("locked");
        }

        Ok(is_locked)
    }
}

/// "admin" 0 | "read" 1 | "write" 2 | "update" 3 | "upload" 4 | "install" 5 | "deploy" 6 | "bridge" 7 | "kill" 8 | "erase" 9
#[instrument(name = "auth" skip_all)]
pub(crate) fn check(
    state: &OrdinaryHostServerState,
    headers: &HeaderMap,
    permission: u8,
    domain: &str,
) -> Result<String, StatusCode> {
    if let Ok(token) = get_bearer_token_as_bytes(headers) {
        match state.auth.verify_access_token(token.as_ref()) {
            Ok((account_name, account_id, claims)) => {
                let span = tracing::info_span!("permission", action = "check", account.name = %account_name, account.id = %account_id);

                span.in_scope(|| {
                    tracing::info!("checking");

                    if account_name == "root" {
                        tracing::info!(role = "root", "granted");
                        return Ok(account_name.to_string());
                    }

                    if domain == "root" {
                        tracing::error!("root-only operation disallowed");
                        return Err(StatusCode::UNAUTHORIZED);
                    }

                    let check_domain = claims.idx(1).as_str();

                    if check_domain != domain {
                        tracing::error!(domain, "token domain '{check_domain}' does not match");
                        return Err(StatusCode::UNAUTHORIZED);
                    }

                    let permissions = claims.idx(2).as_vector();

                    for claim_permission in &permissions {
                        if claim_permission.as_u8() == 0 || claim_permission.as_u8() == permission {
                            tracing::info!(
                                role = match claim_permission.as_u8() {
                                    0 => "admin",
                                    1 => "read",
                                    2 => "write",
                                    3 => "update",
                                    4 => "template",
                                    5 => "function",
                                    6 => "deploy",
                                    7 => "bridge",
                                    8 => "kill",
                                    9 => "erase",
                                    _ => "invalid",
                                },
                                "granted"
                            );

                            match state.account_lock_manager.is_locked(account_name) {
                                Ok(is_locked) => {
                                    if is_locked {
                                        return Err(StatusCode::UNAUTHORIZED);
                                    }
                                }
                                Err(err) => {
                                    tracing::error!(%err, file = %file!(), line = %line!());
                                    return Err(StatusCode::UNAUTHORIZED);
                                }
                            }

                            return Ok(account_name.to_string());
                        }
                    }

                    tracing::error!(
                        permission = match permission {
                            0 => "admin",
                            1 => "read",
                            2 => "write",
                            3 => "update",
                            4 => "template",
                            5 => "function",
                            6 => "deploy",
                            7 => "bridge",
                            8 => "kill",
                            9 => "erase",
                            _ => "invalid",
                        },
                        "not in token permissions"
                    );
                    Err(StatusCode::UNAUTHORIZED)
                })
            }
            Err(err) => {
                tracing::error!(%err, "access denied");
                Err(StatusCode::UNAUTHORIZED)
            }
        }
    } else {
        tracing::error!("invalid token");
        Err(StatusCode::UNAUTHORIZED)
    }
}

#[instrument(name = "auth" skip_all)]
pub(crate) fn get_perms(
    state: &OrdinaryHostServerState,
    headers: &HeaderMap,
    domain: &str,
) -> Result<Vec<u8>, StatusCode> {
    if let Ok(token) = get_bearer_token_as_bytes(headers) {
        match state.auth.verify_access_token(token.as_ref()) {
            Ok((account_name, account_id, claims)) => {
                let span = tracing::info_span!("permission", action = "get", account.name = %account_name, account.id = %account_id);

                span.in_scope(|| {
                    tracing::info!("checking");

                    if account_name == "root" {
                        tracing::info!(role = "root", "granted");
                        return Ok(vec![0]);
                    }

                    if domain == "root" {
                        tracing::error!("root-only operation disallowed");
                        return Err(StatusCode::UNAUTHORIZED);
                    }

                    let check_domain = claims.idx(1).as_str();

                    if check_domain != domain {
                        tracing::error!(domain, "token domain '{check_domain}' does not match");
                        return Err(StatusCode::UNAUTHORIZED);
                    }

                    match state.account_lock_manager.is_locked(account_name) {
                        Ok(is_locked) => {
                            if is_locked {
                                return Err(StatusCode::UNAUTHORIZED);
                            }
                        }
                        Err(err) => {
                            tracing::error!(%err, file = %file!(), line = %line!());
                            return Err(StatusCode::UNAUTHORIZED);
                        }
                    }

                    let mut perms = vec![];

                    for perm in &claims.idx(2).as_vector() {
                        perms.push(perm.as_u8());
                    }

                    Ok(perms)
                })
            }
            Err(err) => {
                tracing::error!(%err, "access denied");
                Err(StatusCode::UNAUTHORIZED)
            }
        }
    } else {
        tracing::error!("invalid token");
        Err(StatusCode::UNAUTHORIZED)
    }
}
