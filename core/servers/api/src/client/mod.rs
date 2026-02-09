use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as b64};
use bytes::{Buf, BufMut, Bytes, BytesMut};
use ordinary_auth::token::{check_exp, extract_hmac_no_check, get_exp};
use ordinary_config::{OrdinaryApiLimits, OrdinaryConfig};
use ordinary_types::flexbuffer_reader_to_json;
use parking_lot::Mutex;
use serde_json::Value;
use std::error::Error;
use std::ffi::OsStr;
use std::fs::DirEntry;
use std::io::BufRead;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use std::{fs::read_to_string, path::Path};
use tracing::instrument;

use crate::api_account_claims;
use ed25519_dalek::{SigningKey, ed25519::signature::SignerMut};
use ordinary_auth::{AuthClient, OsRng};
use reqwest::Client;
use sha2::{Digest, Sha256};
use totp_rs::TOTP;

/// client for interaction with Ordinary API Server
pub struct OrdinaryApiClient<'a> {
    addr: &'a str,
    account: &'a str,
    api_domain: Option<&'a str>,
    danger_accept_invalid_certs: bool,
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

fn get_client(danger_accept_invalid_certs: bool) -> Result<Client, Box<dyn Error>> {
    let mut client_builder = Client::builder().use_rustls_tls().zstd(true);

    if danger_accept_invalid_certs {
        client_builder = client_builder.danger_accept_invalid_certs(true);
    }

    let client = client_builder.build()?;
    Ok(client)
}

fn get_client_dir(domain: &str, account: &str) -> PathBuf {
    Path::new(".ordinary")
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
    #[must_use]
    pub fn new(
        addr: &'a str,
        account: &'a str,
        api_domain: Option<&'a str>,
        danger_accept_invalid_certs: bool,
    ) -> OrdinaryApiClient<'a> {
        tracing::debug!("initializing Ordinary API client");
        OrdinaryApiClient {
            addr,
            account,
            api_domain,
            danger_accept_invalid_certs,
        }
    }

    fn get_password_hash_and_domain(&self, password: &str) -> (Vec<u8>, &'a str) {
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

    pub fn list_accounts() -> Result<Vec<AccountMeta>, Box<dyn Error>> {
        let clients = Path::new(".ordinary").join("clients");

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

    /// register with deployment server
    #[instrument(skip(self, password, invite_code), err)]
    pub async fn register(
        &self,
        password: &str,
        invite_code: &str,
    ) -> Result<(TOTP, String), Box<dyn Error>> {
        let client = get_client(self.danger_accept_invalid_certs)?;

        let (password, domain) = self.get_password_hash_and_domain(password);

        let decoded_invite_token = Bytes::copy_from_slice(&b64.decode(invite_code)?[..]);

        let (state, registration_start_req) = AuthClient::registration_start_req(
            self.account.as_bytes(),
            &password,
            Some(decoded_invite_token),
        )?;

        tracing::info!("registration starting...");
        let res = client
            .put(format!("{}/v1/accounts/registration/start", self.addr))
            .body(compress_zstd(&registration_start_req[..])?)
            .header("Content-Encoding", "zstd")
            .send()
            .await?;

        if !res.status().is_success() {
            return Err("failed 'registration' request".into());
        }

        let registration_start_res = res.bytes().await?;

        let (private_key, registration_finish_req) = AuthClient::registration_finish_req(
            self.account.as_bytes(),
            &password,
            &state,
            &registration_start_res,
        )?;

        tracing::info!("finishing registration...");
        let res = client
            .put(format!("{}/v1/accounts/registration/finish", self.addr))
            .body(compress_zstd(&registration_finish_req[..])?)
            .header("Content-Encoding", "zstd")
            .send()
            .await?;

        if !res.status().is_success() {
            return Err("failed 'registration' request".into());
        }

        let registration_finish_res = res.bytes().await?;

        tracing::info!("registration finished.");

        let (totp, recovery_codes_str) = AuthClient::decrypt_totp_mfa(
            &registration_finish_res,
            private_key,
            domain.into(),
            self.account.into(),
        )?;

        Ok((totp, recovery_codes_str))
    }

    /// log in to deployment server
    #[instrument(skip(self, password, mfa_code), err)]
    pub async fn login(&self, password: &str, mfa_code: &str) -> Result<(), Box<dyn Error>> {
        let client = get_client(self.danger_accept_invalid_certs)?;

        let (password, _) = self.get_password_hash_and_domain(password);
        let (mfa_code, domain) = self.get_password_hash_and_domain(mfa_code);

        let signing_key: SigningKey = SigningKey::generate(&mut OsRng);
        let verifying_key = signing_key.verifying_key();

        let (state, login_start_req) =
            AuthClient::login_start_req(self.account.as_bytes(), &password)?;

        tracing::info!("login starting...");
        let res = client
            .put(format!("{}/v1/accounts/login/start", self.addr))
            .body(compress_zstd(&login_start_req[..])?)
            .header("Content-Encoding", "zstd")
            .send()
            .await?;

        if !res.status().is_success() {
            return Err("failed 'login' request".into());
        }

        let login_start_res = res.bytes().await?;

        let (login_finish_req, session_key) = AuthClient::login_finish_req(
            self.account.as_bytes(),
            &password,
            &mfa_code,
            &state,
            &login_start_res,
            Some(verifying_key.as_bytes()),
        )?;

        tracing::info!("finishing login...");
        let res = client
            .put(format!("{}/v1/accounts/login/finish", self.addr))
            .body(compress_zstd(&login_finish_req[..])?)
            .header("Content-Encoding", "zstd")
            .send()
            .await?;

        if !res.status().is_success() {
            return Err("failed 'login' request".into());
        }

        let login_finish_res = res.bytes().await?;

        tracing::info!("login finished.");
        let refresh_token = AuthClient::decrypt_token(&login_finish_res, &session_key)?;

        tracing::info!("writing refresh token to ./.ordinary/clients...");

        let client_dir = get_client_dir(domain, self.account);
        std::fs::create_dir_all(&client_dir)?;

        std::fs::write(client_dir.join("refresh_token"), refresh_token)?;
        std::fs::write(client_dir.join("signing_key"), signing_key.as_bytes())?;

        let access_token_path = client_dir.join("access_token");

        if std::fs::read(&access_token_path).is_ok() {
            std::fs::remove_file(access_token_path)?;
        }

        self.get_access(None).await?;

        tracing::info!("logged in.");

        Ok(())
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

    /// get access token for deployment server
    pub async fn get_access(&self, duration_s: Option<u32>) -> Result<Vec<u8>, Box<dyn Error>> {
        tracing::info!("checking for access token...");

        let domain = match self.api_domain {
            Some(domain) => domain,
            None => strip_http(self.addr),
        };

        let client_dir = get_client_dir(domain, self.account);

        let access_token = std::fs::read(client_dir.join("access_token"));

        let need_new_token = if let Ok(access_token) = &access_token {
            if access_token.len() < 4 {
                tracing::warn!("access token doesn't have expiration; fetching...");
                true
            } else if !check_exp(access_token)? {
                tracing::warn!("access token expired; refetching...");
                true
            } else {
                false
            }
        } else {
            tracing::warn!("access token not present; fetching...");
            true
        };

        let mut access_token: BytesMut = if need_new_token {
            let mut refresh_token: BytesMut =
                Bytes::copy_from_slice(&std::fs::read(client_dir.join("refresh_token"))?[..])
                    .into();

            if !check_exp(&refresh_token[..])? {
                return Err("expired refresh token. login again".into());
            }

            Self::sign_token(&client_dir, &mut refresh_token, None, None)?;

            let mut client_builder = Client::builder().use_rustls_tls().zstd(true);

            if self.danger_accept_invalid_certs {
                client_builder = client_builder.danger_accept_invalid_certs(true);
            }

            let client = client_builder.build()?;

            let req = AuthClient::access_get_req(&refresh_token);

            let res = client
                .put(format!("{}/v1/accounts/access/get", self.addr))
                .body(compress_zstd(&req[..])?)
                .header("Content-Encoding", "zstd")
                .send()
                .await?;

            if !res.status().is_success() {
                return Err("failed 'access' request".into());
            }

            let access_token = res.bytes().await?;

            tracing::info!("writing access token to ./.ordinary/clients...");
            std::fs::write(client_dir.join("access_token"), &access_token)?;

            tracing::info!("access granted.");
            access_token
        } else {
            tracing::info!("access granted.");
            let token = access_token?;
            Bytes::copy_from_slice(&token[..])
        }
        .into();

        Self::sign_token(&client_dir, &mut access_token, None, duration_s)?;

        Ok(access_token.into())
    }

    #[instrument(skip(self), err)]
    pub async fn reset_password(
        &self,
        old_password: &str,
        mfa_code: &str,
        new_password: &str,
    ) -> Result<(), Box<dyn Error>> {
        let client = get_client(self.danger_accept_invalid_certs)?;

        let (old_password, domain) = self.get_password_hash_and_domain(old_password);
        let (mfa_code, _) = self.get_password_hash_and_domain(mfa_code);

        tracing::info!("resetting password...");

        let (state, login_start_req) =
            AuthClient::reset_password_login_start_req(self.account.as_bytes(), &old_password)?;

        tracing::info!("reset login starting...");
        let login_start_res = client
            .put(format!(
                "{}/v1/accounts/password/reset/login/start",
                self.addr
            ))
            .body(compress_zstd(&login_start_req[..])?)
            .header("Content-Encoding", "zstd")
            .send()
            .await?
            .bytes()
            .await?;

        let signing_key: SigningKey = SigningKey::generate(&mut OsRng);
        let verifying_key = signing_key.verifying_key();

        let (login_finish_req, session_key) = AuthClient::reset_password_login_finish_req(
            self.account.as_bytes(),
            &old_password,
            &mfa_code,
            &state,
            &login_start_res,
            Some(verifying_key.as_bytes()),
        )?;

        tracing::info!("finishing reset login...");
        let login_finish_res = client
            .put(format!(
                "{}/v1/accounts/password/reset/login/finish",
                self.addr
            ))
            .body(compress_zstd(&login_finish_req[..])?)
            .header("Content-Encoding", "zstd")
            .send()
            .await?
            .bytes()
            .await?;

        tracing::info!("reset login finished.");
        let mut reset_token: BytesMut =
            AuthClient::decrypt_token(&login_finish_res, &session_key)?.into();

        let client_dir = get_client_dir(domain, self.account);

        Self::sign_token(&client_dir, &mut reset_token, Some(signing_key), None)?;

        let (new_password, _) = self.get_password_hash_and_domain(new_password);

        let (state, registration_start_req) = AuthClient::password_reset_registration_start_req(
            self.account.as_bytes(),
            &new_password,
        )?;

        tracing::info!("reset re-registration starting...");
        let registration_start_res = client
            .put(format!(
                "{}/v1/accounts/password/reset/registration/start",
                self.addr
            ))
            .body(compress_zstd(&registration_start_req[..])?)
            .header("Content-Encoding", "zstd")
            .header(
                "Authorization",
                format!("Bearer {}", b64.encode(&reset_token[..])),
            )
            .send()
            .await?
            .bytes()
            .await?;

        let registration_finish_req = AuthClient::password_reset_registration_finish_req(
            self.account.as_bytes(),
            &new_password,
            &state,
            &registration_start_res,
        )?;

        tracing::info!("finishing reset re-registration...");
        client
            .put(format!(
                "{}/v1/accounts/password/reset/registration/finish",
                self.addr
            ))
            .body(compress_zstd(&registration_finish_req[..])?)
            .header("Content-Encoding", "zstd")
            .header(
                "Authorization",
                format!("Bearer {}", b64.encode(&reset_token[..])),
            )
            .send()
            .await?
            .bytes()
            .await?;

        tracing::info!("reset re-registration finished.");

        Ok(())
    }

    // todo: /accounts/password/forgot/
    // todo: /accounts/mfa/totp/reset/
    // todo: /accounts/mfa/totp/lost/
    // todo: /accounts/delete/
    // todo: /accounts/recovery-codes/reset/

    /// invite API account
    #[instrument(skip(self), err)]
    pub async fn invite_api_account(
        &self,
        app_domain: &str,
        account_name: &str,
        permissions: Vec<u8>,
    ) -> Result<String, Box<dyn Error>> {
        let client = get_client(self.danger_accept_invalid_certs)?;

        let access_token = self.get_access(None).await?;

        tracing::info!("inviting API account...");

        let mut builder = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
        let mut builder_vec = builder.start_vector();

        builder_vec.push(account_name);
        let mut permissions_vec = builder_vec.start_vector();

        for perm in permissions {
            permissions_vec.push(perm);
        }

        permissions_vec.end_vector();
        builder_vec.end_vector();

        let params = [("d", app_domain)];

        let res = client
            .put(format!("{}/v1/accounts/invite", self.addr))
            .body(compress_zstd(builder.view())?)
            .query(&params)
            .header("Content-Encoding", "zstd")
            .header(
                "Authorization",
                format!("Bearer {}", b64.encode(access_token)),
            )
            .send()
            .await?;

        if !res.status().is_success() {
            return Err("failed 'invite' request".into());
        }

        let invite_token = res.bytes().await?;

        Ok(b64.encode(invite_token))
    }

    /// deploy app to a deployment server
    #[instrument(skip(self), err)]
    pub async fn deploy(&self, proj_path: &str) -> Result<u16, Box<dyn Error>> {
        let client = get_client(self.danger_accept_invalid_certs)?;

        let correlation_id = uuid::Uuid::new_v4().to_string();

        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let app_config: OrdinaryConfig = serde_json::from_str(config_json.as_str())?;
        let api_limits: OrdinaryApiLimits = client
            .get(format!("{}/.ordinary/limits", self.addr))
            .header("x-correlation-id", correlation_id.as_str())
            .send()
            .await?
            .json()
            .await?;

        app_config.check_config_against_limits(&api_limits)?;

        let access_token = self.get_access(None).await?;

        tracing::info!("deploying app...");

        let res = client
            .put(format!("{}/v1/app/deploy", self.addr))
            .body(compress_zstd(config_json.as_bytes())?)
            .header("x-correlation-id", correlation_id)
            .header("Content-Encoding", "zstd")
            .header(
                "Authorization",
                format!("Bearer {}", b64.encode(access_token)),
            )
            .header("Content-Type", "application/json")
            .send()
            .await?;

        let deploy_status = res.status();
        let deploy_res = res.bytes().await?;

        if deploy_res.len() == 2 {
            let port = u16::from_be_bytes([deploy_res[0], deploy_res[1]]);

            tracing::info!("app deployed; running on port :{}.", port);
            Ok(port)
        } else {
            Err(format!("response is not a port number. status: {deploy_status}").into())
        }
    }

    /// patch app config on deployment server
    #[instrument(skip(self), err)]
    pub async fn patch(&self, proj_path: &str) -> Result<u16, Box<dyn Error>> {
        let client = get_client(self.danger_accept_invalid_certs)?;

        let correlation_id = uuid::Uuid::new_v4().to_string();

        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let app_config: OrdinaryConfig = serde_json::from_str(config_json.as_str())?;
        let api_limits: OrdinaryApiLimits = client
            .get(format!("{}/.ordinary/limits", self.addr))
            .header("x-correlation-id", correlation_id.as_str())
            .send()
            .await?
            .json()
            .await?;

        app_config.check_config_against_limits(&api_limits)?;

        let access_token = self.get_access(None).await?;

        tracing::info!("patching app...");
        let patch_res = client
            .put(format!("{}/v1/app/patch", self.addr))
            .body(compress_zstd(config_json.as_bytes())?)
            .header("x-correlation-id", correlation_id)
            .header("Content-Encoding", "zstd")
            .header(
                "Authorization",
                format!("Bearer {}", b64.encode(access_token)),
            )
            .header("Content-Type", "application/json")
            .send()
            .await?
            .bytes()
            .await?;

        if patch_res.len() == 2 {
            let port = u16::from_be_bytes([patch_res[0], patch_res[1]]);

            tracing::info!("app patched; running on port :{}.", port);
            Ok(port)
        } else {
            Err("response is not a port number".into())
        }
    }

    /// kill app on deployment server
    #[instrument(skip(self), err)]
    pub async fn kill(&self, proj_path: &str) -> Result<(), Box<dyn Error>> {
        let client = get_client(self.danger_accept_invalid_certs)?;

        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: OrdinaryConfig = serde_json::from_str(&config_json)?;

        let access_token = self.get_access(None).await?;

        tracing::info!("killing app...");
        client
            .put(format!("{}/v1/app/kill/{}", self.addr, config.domain))
            .query(&[("d", config.domain)])
            .header("Content-Encoding", "zstd")
            .header(
                "Authorization",
                format!("Bearer {}", b64.encode(access_token)),
            )
            .send()
            .await?
            .bytes()
            .await?;

        tracing::info!("app killed.");

        Ok(())
    }

    /// list accounts for an instance
    #[instrument(skip(self), err)]
    pub async fn api_accounts_list(
        &self,
        proj_path: Option<&str>,
    ) -> Result<String, Box<dyn Error>> {
        let client = get_client(self.danger_accept_invalid_certs)?;
        let mut params = vec![];

        if let Some(proj_path) = proj_path {
            let path = Path::new(proj_path).join("ordinary.json");
            let config_json = read_to_string(path)?;

            let config: OrdinaryConfig = serde_json::from_str(&config_json)?;

            params.push(("d", config.domain));
        }

        let access_token = self.get_access(None).await?;

        tracing::info!("fetching...");
        let res = client
            .get(format!("{}/v1/accounts", self.addr))
            .query(&params)
            .header(
                "Authorization",
                format!("Bearer {}", b64.encode(access_token)),
            )
            .send()
            .await?
            .bytes()
            .await?;

        let root = flexbuffers::Reader::get_root(&res[..])?;

        let mut out = vec![];

        for account in &root.as_vector() {
            let mut account_out = vec![];

            let account_name_bytes = account
                .as_vector()
                .idx(0)
                .as_vector()
                .iter()
                .map(|v| v.as_u8())
                .collect::<Vec<u8>>();

            let account_name = std::str::from_utf8(&account_name_bytes)?;
            account_out.push(Value::from(account_name));

            for claim_field in &api_account_claims() {
                let json_val = flexbuffer_reader_to_json(
                    &claim_field.kind,
                    &account.as_vector().idx(claim_field.idx as usize),
                )?;
                account_out.push(json_val);
            }

            out.push(account_out);
        }

        tracing::info!("done.");

        Ok(serde_json::to_string(&out)?)
    }

    /// list accounts for an app
    #[instrument(skip(self), err)]
    pub async fn app_accounts_list(&self, proj_path: &str) -> Result<String, Box<dyn Error>> {
        let client = get_client(self.danger_accept_invalid_certs)?;

        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: OrdinaryConfig = serde_json::from_str(&config_json)?;

        let access_token = self.get_access(None).await?;

        tracing::info!("fetching...");
        let res = client
            .get(format!("{}/v1/app/accounts", self.addr))
            .query(&[("d", config.domain)])
            .header(
                "Authorization",
                format!("Bearer {}", b64.encode(access_token)),
            )
            .send()
            .await?
            .bytes()
            .await?;

        let root = flexbuffers::Reader::get_root(&res[..])?;

        let mut out = vec![];

        for account in &root.as_vector() {
            let mut account_out = vec![];

            let account_name_bytes = account
                .as_vector()
                .idx(0)
                .as_vector()
                .iter()
                .map(|v| v.as_u8())
                .collect::<Vec<u8>>();

            let account_name = std::str::from_utf8(&account_name_bytes)?;
            account_out.push(Value::from(account_name));

            if let Some(auth_config) = &config.auth {
                for claim_field in &auth_config.access_token.claims {
                    let json_val = flexbuffer_reader_to_json(
                        &claim_field.kind,
                        &account.as_vector().idx(claim_field.idx as usize),
                    )?;
                    account_out.push(json_val);
                }
            }

            out.push(account_out);
        }

        tracing::info!("done.");

        Ok(serde_json::to_string(&out)?)
    }

    /// list items by their model index
    #[instrument(skip(self), err)]
    pub async fn items_list(
        &self,
        proj_path: &str,
        model_name: &str,
    ) -> Result<String, Box<dyn Error>> {
        let client = get_client(self.danger_accept_invalid_certs)?;

        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: OrdinaryConfig = serde_json::from_str(&config_json)?;

        let mut idx = None;

        if let Some(model_configs) = &config.models {
            for model_config in model_configs {
                if model_config.name == model_name {
                    idx = Some(model_config.idx);
                    break;
                }
            }
        }

        let access_token = self.get_access(None).await?;

        let Some(model_idx) = idx else {
            return Err("no model by that name".into());
        };

        tracing::info!("fetching...");
        let res = client
            .get(format!("{}/v1/models/items", self.addr,))
            .query(&[("d", config.domain), ("i", model_idx.to_string())])
            .header(
                "Authorization",
                format!("Bearer {}", b64.encode(access_token)),
            )
            .send()
            .await?
            .bytes()
            .await?;

        if res.is_empty() {
            let vec: Vec<u8> = vec![];
            Ok(serde_json::to_string(&vec)?)
        } else {
            let root = flexbuffers::Reader::get_root(&res[..])?;

            let mut out = vec![];

            if let Some(models) = &config.models
                && let Some(model) = models.iter().find(|m| m.idx == model_idx)
            {
                for item in &root.as_vector() {
                    let mut item_out = vec![];

                    for field in &model.fields {
                        let json_val = flexbuffer_reader_to_json(
                            &field.kind,
                            &item.as_vector().idx(field.idx as usize),
                        )?;
                        item_out.push(json_val);
                    }

                    out.push(item_out);
                }
            }

            tracing::info!("done.");

            Ok(serde_json::to_string(&out)?)
        }
    }

    /// write a single asset
    #[instrument(skip(self), err)]
    pub async fn write(&self, proj_path: &str, asset_path: &str) -> Result<(), Box<dyn Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: OrdinaryConfig = serde_json::from_str(&config_json)?;

        if let Some(assets) = config.assets {
            let path = Path::new(proj_path).join(assets.dir_path).join(asset_path);

            if path.ends_with(".DS_Store") {
                tracing::warn!("ignoring .DS_Store");
                return Ok(());
            }

            let content = if assets.minify_css == Some(true)
                && path.extension() == Some(OsStr::new("css"))
                || assets.minify_js == Some(true) && path.extension() == Some(OsStr::new("js"))
            {
                let path = Path::new(proj_path)
                    .join(".ordinary")
                    .join("gen")
                    .join("assets")
                    .join(asset_path);
                std::fs::read(path)?
            } else {
                std::fs::read(&path)?
            };

            let access_token = self.get_access(None).await?;
            let client = get_client(self.danger_accept_invalid_certs)?;

            tracing::info!("writing {} to {}...", asset_path, config.domain);

            let mut should_compress = true;

            if let Some(ext) = path.extension()
                && let Some(ext) = ext.to_str()
            {
                match ext {
                    "png" | "jpg" | "jpeg" | "gif" | "tif" | "tiff" | "bmp" | "apng" | "webp"
                    | "avif" => should_compress = false,
                    _ => (),
                }
            }

            let mut request = client
                .put(format!("{}/v1/assets", self.addr))
                .query(&[("d", config.domain), ("p", asset_path.to_owned())])
                .header(
                    "Authorization",
                    format!("Bearer {}", b64.encode(access_token)),
                );

            if should_compress {
                request = request
                    .body(compress_zstd(&content[..])?)
                    .header("Content-Encoding", "zstd");
            } else {
                request = request.body(content);
            }

            request.send().await?.bytes().await?;

            tracing::info!("write complete.");
        }

        Ok(())
    }

    /// write all assets in assets `dir_path`
    #[instrument(skip(self), err)]
    pub async fn write_all(&self, proj_path: &str) -> Result<(), Box<dyn Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: OrdinaryConfig = serde_json::from_str(&config_json)?;

        let paths: Arc<Mutex<Vec<(String, PathBuf)>>> = Arc::new(Mutex::new(vec![]));

        if let Some(assets) = config.assets {
            tracing::info!("gathering asset paths from {}...", assets.dir_path);

            let parent_path = Path::new(proj_path).join(assets.dir_path);

            traverse(&parent_path, &|entry| {
                if let Ok(path) = entry.path().strip_prefix(&parent_path) {
                    // todo: check against all valid asset extensions
                    if path.extension().is_some()
                        && let Some(path) = path.to_str()
                    {
                        let paths = Arc::clone(&paths);
                        let mut paths = paths.lock();

                        if assets.minify_css == Some(true)
                            && entry.path().extension() == Some(OsStr::new("css"))
                            || assets.minify_js == Some(true)
                                && entry.path().extension() == Some(OsStr::new("js"))
                        {
                            let real_path = Path::new(proj_path)
                                .join(".ordinary")
                                .join("gen")
                                .join("assets")
                                .join(path);
                            paths.push((path.to_string(), real_path));
                        } else {
                            paths.push((path.to_string(), entry.path().clone()));
                        }
                    }
                }
            })?;

            let access_token = self.get_access(None).await?;
            let client = get_client(self.danger_accept_invalid_certs)?;

            let correlation_id = uuid::Uuid::new_v4().to_string();

            let paths = Arc::clone(&paths);
            let paths = paths.lock().clone();

            for (path, file_path) in paths {
                if path.ends_with(".DS_Store") {
                    tracing::warn!("ignoring .DS_Store");
                    return Ok(());
                }

                tracing::info!("writing {} to {}...", path, config.domain);

                let content = std::fs::read(&file_path)?;

                let no_compress = if let Some(ext) = file_path.extension()
                    && let Some(ext) = ext.to_str()
                {
                    matches!(
                        ext,
                        "png"
                            | "apng"
                            | "gif"
                            | "jpg"
                            | "jpeg"
                            | "bmp"
                            | "tif"
                            | "tiff"
                            | "webp"
                            | "avif"
                            | "ico"
                            | "pdf"
                    )
                } else {
                    false
                };

                let mut request = client
                    .put(format!("{}/v1/assets", self.addr))
                    .query(&[("d", config.domain.clone()), ("p", path)])
                    .header("x-correlation-id", correlation_id.clone())
                    .header(
                        "Authorization",
                        format!("Bearer {}", b64.encode(&access_token)),
                    );

                if no_compress {
                    request = request.body(content);
                } else {
                    request = request
                        .body(compress_zstd(&content[..])?)
                        .header("Content-Encoding", "zstd");
                }

                request.send().await?.bytes().await?;
            }

            tracing::info!("all assets written.");
        }

        Ok(())
    }

    #[allow(clippy::too_many_lines)]
    async fn write_frontend_assets(
        addr: &str,
        proj_path: &str,
        config: &OrdinaryConfig,
        access_token: &Vec<u8>,
        danger_accept_invalid_certs: bool,
        correlation_id: &str,
    ) -> Result<(), Box<dyn Error>> {
        let client = get_client(danger_accept_invalid_certs)?;

        if config.auth.is_some() || config.client_events == Some(true) {
            let core_js =
                read_to_string(Path::new(proj_path).join(".ordinary/gen/client/js/core.js"))?
                    .replace("{{ version }}", &config.version)
                    .as_bytes()
                    .to_vec();

            tracing::info!("writing {}/js/core.js to assets...", &config.version);
            client
                .put(format!("{addr}/v1/assets",))
                .query(&[
                    ("d", config.domain.clone()),
                    ("p", format!("{}/js/core.js", &config.version)),
                ])
                .body(compress_zstd(&core_js[..])?)
                .header("x-correlation-id", correlation_id)
                .header("Content-Encoding", "zstd")
                .header(
                    "Authorization",
                    format!("Bearer {}", b64.encode(access_token)),
                )
                .send()
                .await?
                .bytes()
                .await?;
            tracing::info!("{}/js/core.js written to assets.", &config.version);
        }

        // todo: also check for Actions with Json triggered_by
        if config.auth.is_some() {
            let js_client_js =
                read_to_string(Path::new(proj_path).join(".ordinary/gen/client/js/client.js"))?
                    .replace("{{ version }}", &config.version)
                    .as_bytes()
                    .to_vec();

            tracing::info!("writing {}/js/client.js to assets...", &config.version);
            client
                .put(format!("{addr}/v1/assets"))
                .query(&[
                    ("d", config.domain.clone()),
                    ("p", format!("{}/js/client.js", &config.version)),
                ])
                .body(compress_zstd(&js_client_js[..])?)
                .header("x-correlation-id", correlation_id)
                .header("Content-Encoding", "zstd")
                .header(
                    "Authorization",
                    format!("Bearer {}", b64.encode(access_token)),
                )
                .send()
                .await?
                .bytes()
                .await?;
            tracing::info!("{}/js/client.js written to assets.", &config.version);
        }

        if config.auth.is_some()
            || config.client_e2ee == Some(true)
            || config.client_rendering == Some(true)
        {
            let client_js =
                read_to_string(Path::new(proj_path).join(".ordinary/gen/client/wasm/client.js"))?
                    .replace("{{ version }}", &config.version)
                    .as_bytes()
                    .to_vec();
            let client_wasm = std::fs::read(
                Path::new(proj_path).join(".ordinary/gen/client/wasm/client_bg_opt.wasm"),
            )?;

            tracing::info!("writing {}/wasm/client.js to assets...", &config.version);
            client
                .put(format!("{addr}/v1/assets"))
                .query(&[
                    ("d", config.domain.clone()),
                    ("p", format!("{}/wasm/client.js", &config.version)),
                ])
                .body(compress_zstd(&client_js[..])?)
                .header("x-correlation-id", correlation_id)
                .header("Content-Encoding", "zstd")
                .header(
                    "Authorization",
                    format!("Bearer {}", b64.encode(access_token)),
                )
                .send()
                .await?
                .bytes()
                .await?;
            tracing::info!("{}/wasm/client.js written to assets.", &config.version);

            tracing::info!(
                "writing {}/wasm/client_bg.wasm to assets...",
                &config.version
            );
            client
                .put(format!("{addr}/v1/assets"))
                .query(&[
                    ("d", config.domain.clone()),
                    ("p", format!("{}/wasm/client_bg.wasm", &config.version)),
                ])
                .body(compress_zstd(&client_wasm[..])?)
                .header("x-correlation-id", correlation_id)
                .header("Content-Encoding", "zstd")
                .header(
                    "Authorization",
                    format!("Bearer {}", b64.encode(access_token)),
                )
                .send()
                .await?
                .bytes()
                .await?;
            tracing::info!("{}/wasm/client_bg.wasm written to assets.", &config.version);
        }

        Ok(())
    }

    /// upload a single template
    #[instrument(skip(self), err)]
    pub async fn upload(&self, proj_path: &str, template_name: &str) -> Result<(), Box<dyn Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: OrdinaryConfig = serde_json::from_str(&config_json)?;

        let correlation_id = uuid::Uuid::new_v4().to_string();

        if let Some(templates) = &config.templates {
            let access_token = self.get_access(None).await?;

            Self::write_frontend_assets(
                self.addr,
                proj_path,
                &config,
                &access_token,
                self.danger_accept_invalid_certs,
                &correlation_id,
            )
            .await?;

            let client = get_client(self.danger_accept_invalid_certs)?;

            if let Some(template) = templates.iter().find(|t| t.name == template_name) {
                let access_token = self.get_access(None).await?;

                let bin_path = Path::new(proj_path)
                    .join(".ordinary/gen/server")
                    .join(&template.name)
                    .join("target/wasm32-wasip1/release/template.wasm");

                let hash_path = Path::new(proj_path)
                    .join(".ordinary")
                    .join("gen")
                    .join("hashes")
                    .join(&template.name);

                let style_path = hash_path.join("style-src.json");
                let script_path = hash_path.join("script-src.json");

                let mut query = vec![
                    ("d", config.domain.clone()),
                    ("i", template.idx.to_string()),
                ];

                if style_path.exists() {
                    let csp_style_hashes: Vec<String> =
                        serde_json::from_str(&read_to_string(style_path)?)?;

                    if !csp_style_hashes.is_empty() {
                        for hash in csp_style_hashes {
                            query.push(("style_csp", hash));
                        }
                    }
                }

                if script_path.exists() {
                    let csp_script_hashes: Vec<String> =
                        serde_json::from_str(&read_to_string(script_path)?)?;

                    if !csp_script_hashes.is_empty() {
                        for hash in csp_script_hashes {
                            query.push(("script_csp", hash));
                        }
                    }
                }

                let template_bytes = std::fs::read(bin_path)?;

                tracing::info!(
                    "uploading template '{}' to {} with idx {}...",
                    template.name,
                    config.domain,
                    template.idx
                );
                client
                    .put(format!("{}/v1/templates", self.addr))
                    .body(compress_zstd(&template_bytes[..])?)
                    .query(&query)
                    .header("x-correlation-id", correlation_id.as_str())
                    .header("Content-Encoding", "zstd")
                    .header(
                        "Authorization",
                        format!("Bearer {}", b64.encode(&access_token)),
                    )
                    .send()
                    .await?
                    .bytes()
                    .await?;
                tracing::info!("successfully uploaded template '{}'.", template.name);
            }
        }

        Ok(())
    }

    /// upload all templates
    #[instrument(skip(self), err)]
    pub async fn upload_all(&self, proj_path: &str) -> Result<(), Box<dyn Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: OrdinaryConfig = serde_json::from_str(&config_json)?;

        let correlation_id = uuid::Uuid::new_v4().to_string();

        if let Some(templates) = &config.templates {
            let access_token = self.get_access(None).await?;

            Self::write_frontend_assets(
                self.addr,
                proj_path,
                &config,
                &access_token,
                self.danger_accept_invalid_certs,
                &correlation_id,
            )
            .await?;

            let client = get_client(self.danger_accept_invalid_certs)?;

            for template in templates {
                let access_token = self.get_access(None).await?;

                let bin_path = Path::new(proj_path)
                    .join(".ordinary/gen/server")
                    .join(&template.name)
                    .join("target/wasm32-wasip1/release/template.wasm");

                let hash_path = Path::new(proj_path)
                    .join(".ordinary")
                    .join("gen")
                    .join("hashes")
                    .join(&template.name);

                let style_path = hash_path.join("style-src.json");
                let script_path = hash_path.join("script-src.json");

                let mut query = vec![
                    ("d", config.domain.clone()),
                    ("i", template.idx.to_string()),
                ];

                if style_path.exists() {
                    let csp_style_hashes: Vec<String> =
                        serde_json::from_str(&read_to_string(style_path)?)?;

                    if !csp_style_hashes.is_empty() {
                        for hash in csp_style_hashes {
                            query.push(("style_csp", hash));
                        }
                    }
                }

                if script_path.exists() {
                    let csp_script_hashes: Vec<String> =
                        serde_json::from_str(&read_to_string(script_path)?)?;

                    if !csp_script_hashes.is_empty() {
                        for hash in csp_script_hashes {
                            query.push(("script_csp", hash));
                        }
                    }
                }

                let template_bytes = std::fs::read(bin_path)?;

                tracing::info!(
                    "uploading template '{}' to {} with idx {}...",
                    template.name,
                    config.domain,
                    template.idx
                );
                client
                    .put(format!("{}/v1/templates", self.addr))
                    .body(compress_zstd(&template_bytes[..])?)
                    .query(&query)
                    .header("x-correlation-id", correlation_id.as_str())
                    .header("Content-Encoding", "zstd")
                    .header(
                        "Authorization",
                        format!("Bearer {}", b64.encode(&access_token)),
                    )
                    .send()
                    .await?
                    .bytes()
                    .await?;
            }

            tracing::info!("all templates successfully uploaded.");
        }

        Ok(())
    }

    /// install single action
    #[instrument(skip(self), err)]
    pub async fn install(&self, proj_path: &str, action_name: &str) -> Result<(), Box<dyn Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: OrdinaryConfig = serde_json::from_str(&config_json)?;

        let correlation_id = uuid::Uuid::new_v4().to_string();

        if let Some(actions) = &config.actions {
            let access_token = self.get_access(None).await?;

            Self::write_frontend_assets(
                self.addr,
                proj_path,
                &config,
                &access_token,
                self.danger_accept_invalid_certs,
                &correlation_id,
            )
            .await?;

            let client = get_client(self.danger_accept_invalid_certs)?;

            if let Some(action) = actions.iter().find(|t| t.name == action_name) {
                let access_token = self.get_access(None).await?;

                let bin_path = Path::new(proj_path)
                    .join(&action.dir_path)
                    .join("target/wasm32-wasip1/release/action.wasm");

                tracing::info!("{:?}, {}", bin_path, bin_path.exists());

                let action_bytes = std::fs::read(bin_path)?;

                tracing::info!(
                    "installing action '{}' to {} with idx {}...",
                    action.name,
                    config.domain,
                    action.idx
                );

                client
                    .put(format!("{}/v1/actions", self.addr))
                    .query(&[("d", config.domain), ("i", action.idx.to_string())])
                    .body(compress_zstd(&action_bytes[..])?)
                    .header("x-correlation-id", correlation_id.as_str())
                    .header("Content-Encoding", "zstd")
                    .header(
                        "Authorization",
                        format!("Bearer {}", b64.encode(&access_token)),
                    )
                    .send()
                    .await?
                    .bytes()
                    .await?;

                tracing::info!("successfully installed action '{}'.", action.name);
            }
        }

        Ok(())
    }

    /// install all actions
    #[instrument(skip(self), err)]
    pub async fn install_all(&self, proj_path: &str) -> Result<(), Box<dyn Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: OrdinaryConfig = serde_json::from_str(&config_json)?;

        let correlation_id = uuid::Uuid::new_v4().to_string();

        if let Some(actions) = &config.actions {
            let access_token = self.get_access(None).await?;

            Self::write_frontend_assets(
                self.addr,
                proj_path,
                &config,
                &access_token,
                self.danger_accept_invalid_certs,
                &correlation_id,
            )
            .await?;

            let client = get_client(self.danger_accept_invalid_certs)?;

            for action in actions {
                let access_token = self.get_access(None).await?;

                let bin_path = Path::new(proj_path)
                    .join(&action.dir_path)
                    .join("target/wasm32-wasip1/release/action.wasm");

                let action_bytes = std::fs::read(bin_path)?;

                // todo: use tracing fields instead of interpolating everything
                tracing::info!(
                    "installing action '{}' to {} with idx {}...",
                    &action.name,
                    &config.domain,
                    &action.idx
                );
                client
                    .put(format!("{}/v1/actions", self.addr))
                    .body(compress_zstd(&action_bytes[..])?)
                    .query(&[("d", config.domain.clone()), ("i", action.idx.to_string())])
                    .header("x-correlation-id", correlation_id.as_str())
                    .header("Content-Encoding", "zstd")
                    .header(
                        "Authorization",
                        format!("Bearer {}", b64.encode(&access_token)),
                    )
                    .send()
                    .await?
                    .bytes()
                    .await?;
            }

            tracing::info!("all actions successfully installed.");
        }

        Ok(())
    }

    /// update content
    #[instrument(skip(self), err)]
    pub async fn update(&self, proj_path: &str) -> Result<(), Box<dyn Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: OrdinaryConfig = serde_json::from_str(&config_json)?;

        if let Some(content) = config.content {
            let content_path = Path::new(proj_path).join(content.file_path);
            let content_json = read_to_string(content_path)?;

            // todo: do validations down here too, to limit the work the server has to do

            let access_token = self.get_access(None).await?;
            let client = get_client(self.danger_accept_invalid_certs)?;

            tracing::info!("updating content on deployment server...");
            client
                .put(format!("{}/v1/content", self.addr))
                .body(compress_zstd(content_json.as_bytes())?)
                .query(&[("d", config.domain)])
                .header("Content-Encoding", "zstd")
                .header("Content-Type", "application/json")
                .header(
                    "Authorization",
                    format!("Bearer {}", b64.encode(&access_token)),
                )
                .send()
                .await?
                .bytes()
                .await?;
        }

        tracing::info!("content updated.");

        Ok(())
    }

    #[allow(clippy::missing_panics_doc)]
    #[instrument(skip(self), err)]
    pub async fn app_logs(
        &self,
        proj_path: &str,
        query: &str,
        format: &str,
        limit: &Option<usize>,
    ) -> Result<Value, Box<dyn Error>> {
        tracing::info!("fetching logs...");

        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: OrdinaryConfig = serde_json::from_str(&config_json)?;

        let access_token = self.get_access(None).await?;
        let client = get_client(self.danger_accept_invalid_certs)?;

        let mut params = vec![
            ("d", config.domain),
            ("q", query.to_string()),
            ("f", format.to_string()),
        ];

        if let Some(limit) = limit {
            params.push(("l", limit.to_string()));
        }

        let res = client
            .get(format!("{}/v1/app/logs", self.addr))
            .query(&params)
            .header(
                "Authorization",
                format!("Bearer {}", b64.encode(&access_token)),
            )
            .send()
            .await?;

        tracing::info!("fetched");

        if matches!(format, "all" | "top") {
            let lines = res.bytes().await?.reader().lines();

            let mut json = Vec::new();

            for line in lines {
                let line: Value = serde_json::from_str(line?.as_str())?;
                json.push(line);
            }

            json.sort_by(|a, b| {
                let a = a
                    .get("timestamp")
                    .expect("no timestamp")
                    .as_array()
                    .expect("timestamp not string")
                    .first()
                    .expect("no timestamp")
                    .as_str()
                    .expect("not string");
                let b = b
                    .get("timestamp")
                    .expect("no timestamp")
                    .as_array()
                    .expect("timestamp not string")
                    .first()
                    .expect("no timestamp")
                    .as_str()
                    .expect("not string");

                a.cmp(b)
            });

            Ok(Value::Array(json))
        } else {
            let count = res.text().await?.parse::<usize>()?;
            Ok(Value::Number(count.into()))
        }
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
