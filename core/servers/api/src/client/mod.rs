// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

mod ops;

use bytes::{BufMut, BytesMut};
use ordinary_auth::token::{extract_hmac_no_check, get_exp};
use serde_json::Value;
use std::env::home_dir;
use std::error::Error;
use std::fs::DirEntry;
use std::path::Path;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};
use tracing::instrument;

use ed25519_dalek::{SigningKey, ed25519::signature::SignerMut};
use reqwest::Client;
use sha2::{Digest, Sha256};
use totp_rs::TOTP;

/// client for interaction with Ordinary API Server
pub struct OrdinaryApiClient<'a> {
    pub(crate) addr: &'a str,
    pub(crate) account: &'a str,
    pub(crate) api_domain: Option<&'a str>,
    pub(crate) client: Client,
}

fn compress_zstd(val: &[u8]) -> std::io::Result<Vec<u8>> {
    zstd::stream::encode_all(std::io::Cursor::new(val), 17)
}

fn strip_http(addr: &str) -> &str {
    if let Some(stripped) = addr.strip_prefix("https://") {
        return stripped;
    }
    if let Some(stripped) = addr.strip_prefix("http://") {
        return stripped;
    }

    addr
}

fn get_client_dir(domain: &str, account: &str) -> PathBuf {
    home_dir()
        .expect("failed to get home dir")
        .join(".ordinary")
        .join("clients")
        .join(domain)
        .join(account)
}

pub struct AccountMeta {
    pub host: String,
    pub name: String,
    pub project: String,
    pub permissions: Vec<u8>,
    pub refresh_exp: u32,
}

impl<'a> OrdinaryApiClient<'a> {
    pub fn new(
        addr: &'a str,
        account: &'a str,
        api_domain: Option<&'a str>,
        danger_accept_invalid_certs: bool,
        user_agent: &str,
    ) -> Result<OrdinaryApiClient<'a>, Box<dyn Error>> {
        tracing::debug!("initializing Ordinary API client");

        let mut client_builder = Client::builder().use_rustls_tls().zstd(true);
        client_builder = client_builder.user_agent(user_agent);

        if danger_accept_invalid_certs {
            client_builder = client_builder.danger_accept_invalid_certs(true);
        }

        let client = client_builder.build()?;

        Ok(OrdinaryApiClient {
            addr,
            account,
            api_domain,
            client,
        })
    }

    pub(crate) fn get_password_hash_and_domain(&self, password: &str) -> (Vec<u8>, &'a str) {
        let (mut input, domain) = match self.api_domain {
            Some(domain) => (domain.as_bytes().to_vec(), domain),
            None => (
                strip_http(self.addr).as_bytes().to_vec(),
                strip_http(self.addr),
            ),
        };

        input.extend_from_slice(self.account.as_bytes());
        input.extend_from_slice(password.as_bytes());

        let mut hasher = Sha256::new();
        hasher.update(&input);
        let password = hasher.finalize().to_vec();

        (password, domain)
    }

    #[allow(clippy::missing_panics_doc)]
    pub fn list_accounts() -> Result<Vec<AccountMeta>, Box<dyn Error>> {
        let clients = home_dir()
            .expect("failed to get home dir")
            .join(".ordinary")
            .join("clients");

        let mut out = vec![];

        for entry in std::fs::read_dir(&clients)? {
            let path = entry?.path();

            if path.is_dir()
                && let Some(host) = &path.strip_prefix(&clients)?.to_str()
            {
                for entry in std::fs::read_dir(&path)? {
                    let path = entry?.path();

                    if path.is_dir()
                        && let Some(account) = &path.strip_prefix(clients.join(host))?.to_str()
                    {
                        out.push(Self::get_account(host, account)?);
                    }
                }
            }
        }

        Ok(out)
    }

    pub fn get_account(host: &str, account: &str) -> Result<AccountMeta, Box<dyn Error>> {
        let path = get_client_dir(host, account);

        let refresh_token = std::fs::read(path.join("refresh_token"))?;
        let access_token = std::fs::read(path.join("access_token"))?;

        let claims = extract_hmac_no_check(&access_token)?;

        let claims_vec = match flexbuffers::Reader::get_root(
            &claims[..claims.len().checked_sub(4 + 64).unwrap_or(claims.len())],
        ) {
            Ok(v) => v.as_vector(),
            Err(_) => flexbuffers::Reader::get_root(claims)?.as_vector(),
        };

        let project = claims_vec.idx(1).as_str();
        let permissions = claims_vec
            .idx(2)
            .as_vector()
            .iter()
            .map(|r| r.as_u8())
            .collect::<Vec<u8>>();

        Ok(AccountMeta {
            host: (*host).to_owned(),
            name: (*account).to_owned(),
            project: project.to_owned(),
            permissions,
            refresh_exp: get_exp(&refresh_token)?,
        })
    }

    /// register with API server
    #[instrument(skip(self, password, invite_code), err)]
    pub async fn register(
        &self,
        password: &str,
        invite_code: &str,
    ) -> Result<(TOTP, String), Box<dyn Error>> {
        ops::account::register(self, password, &invite_code).await
    }

    /// log in to API server
    #[instrument(skip(self, password, mfa_code), err)]
    pub async fn login(&self, password: &str, mfa_code: &str) -> Result<(), Box<dyn Error>> {
        ops::account::login(self, password, mfa_code).await
    }

    /// get access token for API server
    pub async fn get_access(&self, duration_s: Option<u32>) -> Result<Vec<u8>, Box<dyn Error>> {
        ops::account::get_access(self, duration_s).await
    }

    #[instrument(skip(self), err)]
    pub async fn reset_password(
        &self,
        old_password: &str,
        mfa_code: &str,
        new_password: &str,
    ) -> Result<(), Box<dyn Error>> {
        ops::account::reset_password(self, old_password, mfa_code, new_password).await
    }

    /// invite API account
    #[instrument(skip(self), err)]
    pub async fn invite_api_account(
        &self,
        app_domain: &str,
        account_name: &str,
        permissions: Vec<u8>,
    ) -> Result<String, Box<dyn Error>> {
        ops::account::invite_account(self, app_domain, account_name, permissions).await
    }

    /// list accounts for the API server
    #[instrument(skip(self), err)]
    pub async fn api_accounts_list(
        &self,
        proj_path: Option<&str>,
    ) -> Result<String, Box<dyn Error>> {
        ops::account::accounts_list(self, proj_path).await
    }

    /// deploy app to a API server
    #[instrument(skip(self), err)]
    pub async fn deploy(&self, proj_path: &str) -> Result<u16, Box<dyn Error>> {
        ops::app::deploy(self, proj_path).await
    }

    /// patch app config on API server
    #[instrument(skip(self), err)]
    pub async fn patch(&self, proj_path: &str) -> Result<u16, Box<dyn Error>> {
        ops::app::patch(self, proj_path).await
    }

    /// kill app on API server
    #[instrument(skip(self), err)]
    pub async fn kill(&self, proj_path: &str) -> Result<(), Box<dyn Error>> {
        ops::app::kill(self, proj_path).await
    }

    /// query an app's logs
    #[instrument(skip(self), err)]
    pub async fn app_logs(
        &self,
        proj_path: &str,
        query: &str,
        format: &str,
        limit: &Option<usize>,
    ) -> Result<Value, Box<dyn Error>> {
        ops::app::logs(self, proj_path, query, format, limit).await
    }

    /// list accounts for an app
    #[instrument(skip(self), err)]
    pub async fn app_accounts_list(&self, proj_path: &str) -> Result<String, Box<dyn Error>> {
        ops::app::accounts_list(self, proj_path).await
    }

    /// list app items by their model index
    #[instrument(skip(self), err)]
    pub async fn items_list(
        &self,
        proj_path: &str,
        model_name: &str,
    ) -> Result<String, Box<dyn Error>> {
        ops::app::items_list(self, proj_path, model_name).await
    }

    /// write a single asset
    #[instrument(skip(self), err)]
    pub async fn write(&self, proj_path: &str, asset_path: &str) -> Result<(), Box<dyn Error>> {
        ops::assets::write(self, proj_path, asset_path).await
    }

    /// write all assets in assets `dir_path`
    #[instrument(skip(self), err)]
    pub async fn write_all(&self, proj_path: &str) -> Result<(), Box<dyn Error>> {
        ops::assets::write_all(self, proj_path).await
    }

    /// upload a single template
    #[instrument(skip(self), err)]
    pub async fn upload(&self, proj_path: &str, template_name: &str) -> Result<(), Box<dyn Error>> {
        ops::templates::upload(self, proj_path, template_name).await
    }

    /// upload all templates
    #[instrument(skip(self), err)]
    pub async fn upload_all(&self, proj_path: &str) -> Result<(), Box<dyn Error>> {
        ops::templates::upload_all(self, proj_path).await
    }

    /// install single action
    #[instrument(skip(self), err)]
    pub async fn install(&self, proj_path: &str, action_name: &str) -> Result<(), Box<dyn Error>> {
        ops::actions::install(self, proj_path, action_name).await
    }

    /// install all actions
    #[instrument(skip(self), err)]
    pub async fn install_all(&self, proj_path: &str) -> Result<(), Box<dyn Error>> {
        ops::actions::install_all(self, proj_path).await
    }

    /// update content
    #[instrument(skip(self), err)]
    pub async fn update(&self, proj_path: &str) -> Result<(), Box<dyn Error>> {
        ops::content::update(self, proj_path).await
    }

    fn sign_token(
        client_dir: &Path,
        token: &mut BytesMut,
        signing_key: Option<SigningKey>,
        duration_s: Option<u32>,
    ) -> Result<(), Box<dyn Error>> {
        let client_exp = u32::try_from(
            match SystemTime::now()
                .checked_add(Duration::from_secs(u64::from(duration_s.unwrap_or(3))))
            {
                Some(v) => v,
                None => return Err("failed to add".into()),
            }
            .duration_since(SystemTime::UNIX_EPOCH)?
            .as_secs(),
        )?;

        token.put_u32(client_exp);

        let mut signing_key = if let Some(sk) = signing_key {
            sk
        } else {
            let signing_key_bytes: [u8; 32] =
                match std::fs::read(client_dir.join("signing_key"))?.try_into() {
                    Ok(v) => v,
                    Err(_) => return Err("failed to convert".into()),
                };

            let signing_key: SigningKey = SigningKey::from_bytes(&signing_key_bytes);
            signing_key
        };

        let signature = signing_key.sign(&token[..]);

        token.put(&signature.to_bytes()[..]);

        Ok(())
    }
}

pub fn traverse(dir: &Path, cb: &dyn Fn(&DirEntry)) -> std::io::Result<()> {
    if dir.is_dir() {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                traverse(&path, cb)?;
            } else {
                cb(&entry);
            }
        }
    }
    Ok(())
}
