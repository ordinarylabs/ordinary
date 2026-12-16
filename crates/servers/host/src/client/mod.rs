// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

mod ops;

use aes_gcm::aead::rand_core::Rng;
use anyhow::bail;
use bytes::{BufMut, Bytes, BytesMut};
use fs_err::DirEntry;
use ordinary_auth::token::{extract_hmac_no_check, get_exp};
use std::env::home_dir;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tracing::{Level, instrument};

use crate::PortsResponse;
use ed25519_dalek::{Signer, SigningKey};
use getrandom::SysRng;
use ordinary_auth::oidc::reqwest::header;
use ordinary_monitor::LogFileMetadata;
use ordinary_server_utils::{X_CORRELATION_ID, X_REQUEST_ID};
use ordinary_storage::SecretsStore;
use rand_chacha::rand_core::SeedableRng;
use reqwest::{Client, Response};
use saferlmdb::Environment;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use totp_rs::Totp;
use uuid::Uuid;

/// client for interaction with Ordinary host server
pub struct OrdinaryHostClient<'a> {
    pub(crate) addr: &'a str,
    pub(crate) account: &'a str,
    pub(crate) host_domain: Option<&'a str>,
    pub(crate) client: Client,
    pub(crate) correlation_id: Option<Uuid>,
    pub(crate) secrets_store: Arc<SecretsStore>,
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

fn get_client_dir(domain: &str, account: &str) -> anyhow::Result<PathBuf> {
    let client_dir = home_dir()
        .expect("failed to get home dir")
        .join(".ordinary")
        .join("clients")
        .join(domain)
        .join(account);

    if !client_dir.exists() {
        fs_err::create_dir_all(&client_dir)?;
    }

    Ok(client_dir)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AccountMeta {
    pub refresh_token_id: String,
    pub access_token_id: String,
    pub host: String,
    pub domain: String,
    pub name: String,
    pub project: String,
    pub permissions: Vec<u8>,
    pub refresh_exp: u64,
    pub access_exp: u64,
}

impl<'a> OrdinaryHostClient<'a> {
    pub fn new(
        addr: &'a str,
        account: &'a str,
        host_domain: Option<&'a str>,
        danger_accept_invalid_certs: bool,
        user_agent: &str,
        correlation_id: bool,
        secrets_store: Arc<SecretsStore>,
    ) -> anyhow::Result<OrdinaryHostClient<'a>> {
        tracing::debug!("initializing Ordinary host client");

        let mut client_builder = Client::builder()
            .use_rustls_tls()
            .zstd(true)
            .user_agent(user_agent);

        if danger_accept_invalid_certs {
            client_builder = client_builder.danger_accept_invalid_certs(true);
        }

        let client = client_builder.build()?;

        Ok(OrdinaryHostClient {
            addr,
            account,
            host_domain,
            client,
            correlation_id: correlation_id.then(Uuid::new_v4),
            secrets_store,
        })
    }

    pub async fn post(
        &self,
        path: &str,
        body: Bytes,
        should_compress: bool,
        token: Option<&str>,
    ) -> anyhow::Result<Response> {
        let correlation_id = self.correlation_id.unwrap_or(Uuid::new_v4()).to_string();
        let url = format!("{}{path}", self.addr);

        let mut req = self
            .client
            .post(&url)
            .header(X_CORRELATION_ID, correlation_id.as_str());

        if should_compress {
            req = req
                .body(compress_zstd(body.as_ref())?)
                .header(header::CONTENT_ENCODING, "zstd"); // todo: "zstd" should be constant
        } else {
            req = req.body(compress_zstd(body.as_ref())?);
        }

        if let Some(token) = token {
            req = req.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }

        let res = req.send().await?;

        let status = res.status();

        if !status.is_success() {
            let rid = res
                .headers()
                .get(X_REQUEST_ID)
                .map_or("none", |id| id.to_str().unwrap_or("none"))
                .to_string();

            if let Ok(text) = res.text().await {
                bail!("failed POST {url} request. {text}, status: {status}, x-request-id: {rid}");
            }

            bail!("failed POST {url} request. status: {status}, x-request-id: {rid}");
        }

        Ok(res)
    }

    pub fn secrets_store(
        username: &str,
        env: &Arc<Environment>,
    ) -> anyhow::Result<Arc<SecretsStore>> {
        let entry = keyring::Entry::new("ordinary", username)?;

        let secret_key: [u8; 32] = if let Ok(secret) = entry.get_secret() {
            match secret.try_into() {
                Ok(key) => key,
                Err(_) => bail!("failed to convert stored secret to 32 byte key"),
            }
        } else {
            let mut key = [0u8; 32];
            let mut rng = rand_chacha::ChaCha20Rng::try_from_rng(&mut SysRng)?;

            rng.fill_bytes(&mut key[..]);

            entry.set_secret(key.as_ref())?;

            key
        };

        let secrets_store = SecretsStore::new(env, secret_key)?;
        Ok(Arc::new(secrets_store))
    }

    #[must_use]
    pub fn host(&self) -> &str {
        self.host_domain.unwrap_or(strip_http(self.addr))
    }

    pub(crate) fn get_password_hash_and_domain(&self, password: &str) -> (Vec<u8>, &'a str) {
        let (mut input, domain) = match self.host_domain {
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

    pub fn set_host(domain: &str, account: &str, addr: &str) -> anyhow::Result<()> {
        let client_dir = get_client_dir(domain, account)?;
        let host = strip_http(addr);

        fs_err::write(client_dir.join("host"), host)?;

        Ok(())
    }

    pub fn get_host(domain: &str, account: &str) -> anyhow::Result<String> {
        let client_dir = get_client_dir(domain, account)?;
        let host = fs_err::read_to_string(client_dir.join("host"))?;

        Ok(host)
    }

    #[expect(clippy::missing_panics_doc)]
    pub fn get_device_id() -> anyhow::Result<String> {
        let cli_path = home_dir()
            .expect("failed to get home dir")
            .join(".ordinary")
            .join("cli");

        if !cli_path.exists() {
            fs_err::create_dir_all(&cli_path)?;
        }

        let device_id_path = cli_path.join("device");

        if device_id_path.exists() {
            Ok(fs_err::read_to_string(device_id_path)?)
        } else {
            let uuid_string = Uuid::new_v4().to_string();

            let mut device_id_file = fs_err::File::create(device_id_path)?;
            device_id_file.write_all(uuid_string.as_bytes())?;

            Ok(uuid_string)
        }
    }

    #[expect(clippy::missing_panics_doc)]
    pub fn list_accounts() -> anyhow::Result<Vec<(String, String, String)>> {
        let clients = home_dir()
            .expect("failed to get home dir")
            .join(".ordinary")
            .join("clients");

        if !clients.exists() {
            return Ok(vec![]);
        }

        let mut out = vec![];

        for entry in fs_err::read_dir(&clients)? {
            let path = entry?.path();

            if path.is_dir()
                && let Some(domain) = &path.strip_prefix(&clients)?.to_str()
            {
                for entry in fs_err::read_dir(&path)? {
                    let path = entry?.path();

                    if path.is_dir()
                        && let Some(account) = path.strip_prefix(clients.join(domain))?.to_str()
                    {
                        let host = Self::get_host(domain, account)?;
                        out.push((host, domain.to_string(), account.to_string()));
                    }
                }
            }
        }

        Ok(out)
    }

    #[expect(clippy::missing_panics_doc)]
    pub fn list_accounts_meta(&self) -> anyhow::Result<Vec<AccountMeta>> {
        let clients = home_dir()
            .expect("failed to get home dir")
            .join(".ordinary")
            .join("clients");

        if !clients.exists() {
            return Ok(vec![]);
        }

        let mut out = vec![];

        for entry in fs_err::read_dir(&clients)? {
            let path = entry?.path();

            if path.is_dir()
                && let Some(domain) = &path.strip_prefix(&clients)?.to_str()
            {
                for entry in fs_err::read_dir(&path)? {
                    let path = entry?.path();

                    if path.is_dir()
                        && let Some(account) = path.strip_prefix(clients.join(domain))?.to_str()
                    {
                        let host = Self::get_host(domain, account)?;
                        out.push(self.get_account(&host, domain, account)?);
                    }
                }
            }
        }

        Ok(out)
    }

    pub fn get_account(
        &self,
        host: &str,
        domain: &str,
        account: &str,
    ) -> anyhow::Result<AccountMeta> {
        tracing::debug!("getting account");

        let refresh_token;

        let (refresh_id, refresh_exp) = if let Ok(rt) = self.read_refresh_token(domain, account) {
            refresh_token = rt;

            tracing::debug!("extracting refresh token claims");
            let claims = extract_hmac_no_check(&refresh_token)?;

            let system_claims = match flexbuffers::Reader::get_root(
                &claims[..claims.len().checked_sub(8 + 64).unwrap_or(claims.len())],
            ) {
                Ok(v) => v.as_vector(),
                Err(_) => flexbuffers::Reader::get_root(claims)?.as_vector(),
            };

            let token_uuid_bytes: [u8; 16] = system_claims.idx(0).as_blob().0.try_into()?;

            let token_uuid_str = Uuid::from_bytes(token_uuid_bytes).to_string();

            (token_uuid_str, get_exp(&refresh_token)?)
        } else {
            tracing::warn!(%domain, %account, %host, "refresh token not stored");
            ("token not stored".to_string(), 0)
        };

        let access_token;

        let (access_id, access_exp, project, permissions) =
            if let Ok(at) = self.read_access_token(domain, account) {
                access_token = at;

                tracing::debug!("extracting access token claims");
                let claims = extract_hmac_no_check(&access_token)?;

                let claims_vec = match flexbuffers::Reader::get_root(
                    &claims[..claims.len().checked_sub(8 + 64).unwrap_or(claims.len())],
                ) {
                    Ok(v) => v.as_vector(),
                    Err(_) => flexbuffers::Reader::get_root(claims)?.as_vector(),
                };

                let system_claims = claims_vec.idx(0).as_vector();
                let token_uuid_bytes: [u8; 16] = system_claims.idx(0).as_blob().0.try_into()?;

                let token_uuid_str = Uuid::from_bytes(token_uuid_bytes).to_string();

                let project = claims_vec.idx(1).as_str();
                let permissions = claims_vec
                    .idx(2)
                    .as_vector()
                    .iter()
                    .map(|r| r.as_u8())
                    .collect::<Vec<u8>>();

                (
                    token_uuid_str,
                    get_exp(&access_token)?,
                    project,
                    permissions,
                )
            } else {
                tracing::warn!(%domain, %account, %host, "access token not stored");
                ("token not stored".to_string(), 0, "", vec![])
            };

        Ok(AccountMeta {
            refresh_token_id: refresh_id,
            access_token_id: access_id,
            host: (*host).to_owned(),
            domain: (*domain).to_owned(),
            name: (*account).to_owned(),
            project: project.to_owned(),
            permissions,
            refresh_exp,
            access_exp,
        })
    }

    /// register with host server
    #[instrument(skip_all, err)]
    pub async fn host_register(
        &self,
        password: &str,
        invite_code: &str,
    ) -> anyhow::Result<(Totp, String)> {
        ops::account::register(self, password, invite_code).await
    }

    /// log in to host server
    #[instrument(skip_all, err)]
    pub async fn host_login(&self, password: &str, mfa_code: &str) -> anyhow::Result<()> {
        ops::account::login(self, password, mfa_code).await
    }

    /// get access token for host server
    pub async fn host_get_access(
        &self,
        duration_s: Option<u32>,
        correlation_id: Option<String>,
    ) -> anyhow::Result<Vec<u8>> {
        ops::account::get_access(self, duration_s, correlation_id).await
    }

    /// reset host account password
    #[instrument(skip_all, err)]
    pub async fn host_reset_password(
        &self,
        old_password: &str,
        mfa_code: &str,
        new_password: &str,
    ) -> anyhow::Result<()> {
        ops::account::reset_password(self, old_password, mfa_code, new_password).await
    }

    /// recover forgotten host account password
    #[instrument(skip_all, err)]
    pub async fn host_forgot_password(
        &self,
        new_password: &str,
        recovery_code: &str,
    ) -> anyhow::Result<()> {
        // todo: forgot password should include MFA code?
        ops::account::forgot_password(self, new_password, recovery_code).await
    }

    /// reset MFA TOTP secret for host account
    #[instrument(skip_all, err)]
    pub async fn host_mfa_totp_reset(
        &self,
        password: &str,
        mfa_code: &str,
    ) -> anyhow::Result<Totp> {
        ops::account::mfa_totp_reset(self, password, mfa_code).await
    }

    /// recover lost MFA TOTP secret for host account
    #[instrument(skip_all, err)]
    pub async fn host_mfa_totp_lost(
        &self,
        password: &str,
        recovery_code: &str,
    ) -> anyhow::Result<Totp> {
        ops::account::mfa_totp_lost(self, password, recovery_code).await
    }

    /// reset host account recovery codes
    #[instrument(skip_all, err)]
    pub async fn host_recovery_codes_reset(
        &self,
        password: &str,
        mfa_code: &str,
    ) -> anyhow::Result<String> {
        ops::account::recovery_codes_reset(self, password, mfa_code).await
    }

    /// delete host account
    #[instrument(skip_all, err)]
    pub async fn host_delete_account(&self, password: &str, mfa_code: &str) -> anyhow::Result<()> {
        ops::account::delete(self, password, mfa_code).await
    }

    /// invite host account
    #[instrument(skip(self), err)]
    pub async fn host_invite_account(
        &self,
        app_domain: &str,
        account_name: &str,
        permissions: Vec<u8>,
    ) -> anyhow::Result<String> {
        ops::account::invite_account(self, app_domain, account_name, permissions).await
    }

    /// list accounts for the host server
    #[instrument(skip(self), err)]
    pub async fn host_accounts_list(&self, proj_path: Option<&str>) -> anyhow::Result<String> {
        ops::account::accounts_list(self, proj_path).await
    }

    /// deploy host configuration
    #[instrument(skip(self), err)]
    pub async fn host_deploy(&self, proj_path: &str) -> anyhow::Result<()> {
        ops::deploy::deploy(self, proj_path).await
    }

    /// upload single extension
    #[instrument(skip(self), err)]
    pub async fn extensions_upload(
        &self,
        proj_path: &str,
        extension_name: &str,
    ) -> anyhow::Result<()> {
        ops::extensions::upload(self, proj_path, extension_name).await
    }

    /// upload all extensions
    #[instrument(skip(self), err)]
    pub async fn extensions_upload_all(&self, proj_path: &str) -> anyhow::Result<()> {
        ops::extensions::upload_all(self, proj_path).await
    }

    /// deploy app to a host server
    #[instrument(skip(self), err)]
    pub async fn app_deploy(
        &self,
        proj_path: &str,
        skip_limits_check: bool,
    ) -> anyhow::Result<PortsResponse> {
        ops::app::deploy(self, proj_path, skip_limits_check).await
    }

    /// kill app on host server
    #[instrument(skip(self), err)]
    pub async fn app_kill(&self, proj_path: &str) -> anyhow::Result<()> {
        ops::app::kill(self, proj_path).await
    }

    /// restart app on host server
    #[instrument(skip(self), err)]
    pub async fn app_restart(&self, proj_path: &str) -> anyhow::Result<PortsResponse> {
        ops::app::restart(self, proj_path).await
    }

    /// erase app on host server
    #[instrument(skip(self), err)]
    pub async fn app_erase(&self, proj_path: &str) -> anyhow::Result<()> {
        ops::app::erase(self, proj_path).await
    }

    /// locks an account
    #[instrument(skip_all, err)]
    pub async fn root_lock_account(&self, account: &str) -> anyhow::Result<()> {
        ops::root::set_lock(self, None, account, true).await
    }

    /// unlocks a locked account
    #[instrument(skip_all, err)]
    pub async fn root_unlock_account(&self, account: &str) -> anyhow::Result<()> {
        ops::root::set_lock(self, None, account, false).await
    }

    /// get the local logs metadata
    #[instrument(skip_all, err)]
    pub fn root_logs_local_metadata(&self) -> anyhow::Result<Vec<LogFileMetadata>> {
        ops::logs::logs_local_metadata("root", false, None)
    }

    /// get the remote logs metadata
    #[instrument(skip_all, err)]
    pub async fn root_logs_remote_metadata(&self) -> anyhow::Result<Vec<LogFileMetadata>> {
        ops::logs::logs_remote_metadata(self, "root", None, false, None).await
    }

    /// sync system logs
    #[instrument(skip_all, err)]
    pub async fn root_logs_sync(
        &self,
        force: Option<bool>,
        file: Option<&str>,
    ) -> anyhow::Result<()> {
        ops::logs::logs_sync(self, "root", force, file, false, None).await
    }

    /// list system log files
    #[instrument(skip_all, err)]
    pub fn root_logs_file_list(&self) -> anyhow::Result<()> {
        ops::logs::logs_file_list("root", None)
    }

    /// read system log file
    #[instrument(skip_all, err)]
    pub fn root_logs_file_read(&self, name: &str) -> anyhow::Result<()> {
        ops::logs::logs_file_read("root", name, None)
    }

    /// read all system log files
    #[instrument(skip_all, err)]
    pub fn root_logs_file_read_all(&self) -> anyhow::Result<()> {
        ops::logs::logs_file_read_all("root", None)
    }

    /// get the local logs metadata
    #[instrument(skip_all, err)]
    pub fn app_logs_local_metadata(
        &self,
        proj_path: &str,
        host: Option<&str>,
    ) -> anyhow::Result<Vec<LogFileMetadata>> {
        ops::logs::logs_local_metadata(proj_path, true, host)
    }

    /// get the remote logs metadata
    #[instrument(skip_all, err)]
    pub async fn app_logs_remote_metadata(
        &self,
        proj_path: &str,
        host: Option<&str>,
    ) -> anyhow::Result<Vec<LogFileMetadata>> {
        ops::logs::logs_remote_metadata(self, proj_path, None, true, host).await
    }

    /// sync an app's logs
    #[instrument(skip_all, err)]
    pub async fn app_logs_sync(
        &self,
        proj_path: &str,
        force: Option<bool>,
        file: Option<&str>,
        host: Option<&str>,
    ) -> anyhow::Result<()> {
        ops::logs::logs_sync(self, proj_path, force, file, true, host).await
    }

    /// list app log files
    #[instrument(skip_all, err)]
    pub fn app_logs_file_list(&self, project_path: &str, host: Option<&str>) -> anyhow::Result<()> {
        ops::logs::logs_file_list(project_path, host)
    }

    /// read app log file
    #[instrument(skip_all, err)]
    pub fn app_logs_file_read(
        &self,
        project_path: &str,
        name: &str,
        host: Option<&str>,
    ) -> anyhow::Result<()> {
        ops::logs::logs_file_read(project_path, name, host)
    }

    /// read all app log files
    #[instrument(skip_all, err)]
    pub fn app_logs_file_read_all(
        &self,
        project_path: &str,
        host: Option<&str>,
    ) -> anyhow::Result<()> {
        ops::logs::logs_file_read_all(project_path, host)
    }

    /// list accounts for an app
    #[instrument(skip(self), err)]
    pub async fn app_accounts_list(&self, proj_path: &str) -> anyhow::Result<String> {
        ops::app::accounts_list(self, proj_path).await
    }

    /// list app items by their model index
    #[instrument(skip(self), err)]
    pub async fn database_item_put(
        &self,
        proj_path: &str,
        model_name: &str,
        body: Bytes,
        item_uuid: Option<&str>,
    ) -> anyhow::Result<Uuid> {
        ops::models::item_put(self, proj_path, model_name, body, item_uuid).await
    }

    /// list app items by their model index
    #[instrument(skip(self), err)]
    pub async fn database_items_seed(&self, proj_path: &str) -> anyhow::Result<()> {
        ops::models::items_seed(self, proj_path).await
    }

    /// list app items by their model index
    #[instrument(skip(self), err)]
    pub async fn database_items_list(
        &self,
        proj_path: &str,
        model_name: &str,
    ) -> anyhow::Result<String> {
        ops::models::items_list(self, proj_path, model_name).await
    }

    /// write a single asset
    #[instrument(skip(self), err)]
    pub async fn assets_write(&self, proj_path: &str, asset_path: &str) -> anyhow::Result<()> {
        ops::assets::write(self, proj_path, asset_path).await
    }

    /// write all assets in assets `dir_path`
    #[instrument(skip(self), err)]
    pub async fn assets_write_all(&self, proj_path: &str) -> anyhow::Result<()> {
        ops::assets::write_all(self, proj_path).await
    }

    /// prune all assets that do not exist locally
    #[instrument(skip(self), err)]
    pub async fn assets_prune(&self, proj_path: &str) -> anyhow::Result<()> {
        ops::assets::prune(self, proj_path).await
    }

    /// delete all assets
    #[instrument(skip(self), err)]
    pub async fn assets_delete_all(
        &self,
        proj_path: &str,
        skip: Vec<String>,
    ) -> anyhow::Result<()> {
        ops::assets::delete_all(self, proj_path, skip).await
    }

    /// upload single function
    #[instrument(skip(self), err)]
    pub async fn functions_upload(
        &self,
        proj_path: &str,
        function_name: &str,
    ) -> anyhow::Result<()> {
        ops::functions::upload(self, proj_path, function_name).await
    }

    /// upload all functions
    #[instrument(skip(self), err)]
    pub async fn functions_upload_all(&self, proj_path: &str) -> anyhow::Result<()> {
        ops::functions::upload_all(self, proj_path).await
    }

    /// store host secret
    #[instrument(skip(self, secret), err)]
    pub async fn host_secrets_store(
        &self,
        proj_path: &str,
        name: &str,
        secret: &[u8],
    ) -> anyhow::Result<()> {
        ops::secrets::host_store(self, proj_path, name, secret).await
    }

    /// store app secret
    #[instrument(skip(self, secret), err)]
    pub async fn app_secrets_store(
        &self,
        proj_path: &str,
        name: &str,
        secret: &[u8],
    ) -> anyhow::Result<()> {
        ops::secrets::app_store(self, proj_path, name, secret).await
    }

    fn sign_token(
        &self,
        domain: &str,
        account: &str,
        token: &mut BytesMut,
        signing_key: Option<SigningKey>,
        duration_s: Option<u32>,
    ) -> anyhow::Result<()> {
        let client_exp = match SystemTime::now()
            .checked_add(Duration::from_secs(u64::from(duration_s.unwrap_or(3))))
        {
            Some(v) => v,
            None => bail!("failed to add"),
        }
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_secs();

        token.put_u64(client_exp);

        let signing_key = if let Some(sk) = signing_key {
            sk
        } else {
            let signing_key_bytes: [u8; 32] =
                match self.read_signing_key(domain, account)?.as_ref().try_into() {
                    Ok(v) => v,
                    Err(_) => bail!("failed to convert"),
                };

            let signing_key: SigningKey = SigningKey::from_bytes(&signing_key_bytes);
            signing_key
        };

        let signature = signing_key.sign(&token[..]);

        token.put(&signature.to_bytes()[..]);

        Ok(())
    }

    #[instrument(skip(self, key), err(level = Level::WARN))]
    fn save_signing_key(&self, domain: &str, account: &str, key: &[u8]) -> anyhow::Result<()> {
        let domain = strip_http(domain);
        let id = format!("ORDINARY#CLI#SIGNING_KEY#{domain}#{account}");

        self.secrets_store.put(&id, key)?;

        Ok(())
    }

    #[instrument(skip(self), err(level = Level::WARN))]
    fn read_signing_key(&self, domain: &str, account: &str) -> anyhow::Result<Bytes> {
        let domain = strip_http(domain);
        let id = format!("ORDINARY#CLI#SIGNING_KEY#{domain}#{account}");

        let Some(signing_key) = self.secrets_store.get(&id)? else {
            bail!("signing_key not found");
        };

        Ok(signing_key)
    }

    #[instrument(skip(self, token), err(level = Level::WARN))]
    fn save_refresh_token(&self, domain: &str, account: &str, token: &[u8]) -> anyhow::Result<()> {
        let domain = strip_http(domain);
        let id = format!("ORDINARY#CLI#REFRESH_TOKEN#{domain}#{account}");

        self.secrets_store.put(&id, token)?;

        Ok(())
    }

    #[instrument(skip(self), err(level = Level::WARN))]
    fn read_refresh_token(&self, domain: &str, account: &str) -> anyhow::Result<Bytes> {
        let domain = strip_http(domain);
        let id = format!("ORDINARY#CLI#REFRESH_TOKEN#{domain}#{account}");

        let Some(refresh_token) = self.secrets_store.get(&id)? else {
            bail!("refresh_token not found");
        };

        Ok(refresh_token)
    }

    #[instrument(skip(self, signing_key, refresh_token), err(level = Level::WARN))]
    pub fn save_credentials(
        &self,
        domain: &str,
        account: &str,
        signing_key: &[u8],
        refresh_token: &[u8],
    ) -> anyhow::Result<()> {
        self.save_signing_key(domain, account, signing_key)?;
        self.save_refresh_token(domain, account, refresh_token)?;

        Ok(())
    }

    #[instrument(skip(self))]
    pub fn clear_credentials(&self, domain: &str, account: &str) {
        let domain = strip_http(domain);

        let id = format!("ORDINARY#CLI#SIGNING_KEY#{domain}#{account}");
        if let Err(err) = self.secrets_store.del(&id) {
            tracing::warn!(%err);
        }

        let id = format!("ORDINARY#CLI#REFRESH_TOKEN#{domain}#{account}");
        if let Err(err) = self.secrets_store.del(&id) {
            tracing::warn!(%err);
        }
    }

    #[instrument(skip(self))]
    pub fn clear_access_token(&self, domain: &str, account: &str) {
        let domain = strip_http(domain);
        let id = format!("ORDINARY#CLI#ACCESS_TOKEN#{domain}#{account}");

        if let Err(err) = self.secrets_store.del(&id) {
            tracing::warn!(%err);
        }
    }

    #[instrument(skip(token, self), err(level = Level::WARN))]
    fn save_access_token(&self, domain: &str, account: &str, token: &[u8]) -> anyhow::Result<()> {
        let domain = strip_http(domain);
        let id = format!("ORDINARY#CLI#ACCESS_TOKEN#{domain}#{account}");

        self.secrets_store.put(&id, token)?;

        Ok(())
    }

    #[instrument(skip(self), err(level = Level::WARN))]
    fn read_access_token(&self, domain: &str, account: &str) -> anyhow::Result<Bytes> {
        let domain = strip_http(domain);
        let id = format!("ORDINARY#CLI#ACCESS_TOKEN#{domain}#{account}");

        let Some(access_token) = self.secrets_store.get(&id)? else {
            bail!("access_token not found");
        };

        Ok(access_token)
    }
}

pub fn traverse(dir: &Path, cb: &dyn Fn(&DirEntry)) -> std::io::Result<()> {
    if dir.is_dir() {
        for entry in fs_err::read_dir(dir)? {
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
