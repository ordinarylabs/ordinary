use base64::{Engine, engine::general_purpose::STANDARD as b64};
use bytes::{BufMut, Bytes, BytesMut};
use cbwaw::token::check_exp;
use configinator::AppConfig;
use notatype::flexbuffer_reader_to_json;
use parking_lot::Mutex;
use serde_json::Value;
use std::error::Error;
use std::ffi::OsStr;
use std::fs::DirEntry;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use std::{fs::read_to_string, path::Path};
use tracing::instrument;

use crate::admin_account_claims;
use cbwaw::{AuthClient, OsRng};
use ed25519_dalek::{SigningKey, ed25519::signature::SignerMut};
use sha2::{Digest, Sha256};
use totp_rs::TOTP;

/// client for admin interaction with deployment servers
pub struct AdminClient {}

fn compress_zstd(val: &[u8]) -> std::io::Result<Vec<u8>> {
    zstd::stream::encode_all(std::io::Cursor::new(val), 4)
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

impl AdminClient {
    /// register with deployment server
    #[instrument(skip(password, invite_code), err)]
    pub async fn register(
        addr: &str,
        account: &str,
        password: &str,
        invite_code: &str,
        danger_accept_invalid_certs: bool,
        domain: Option<&str>,
    ) -> Result<(TOTP, String), Box<dyn Error>> {
        let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

        if danger_accept_invalid_certs {
            client_builder = client_builder.danger_accept_invalid_certs(true)
        }

        let client = client_builder.build()?;

        let (mut input, domain) = match domain {
            Some(domain) => (domain.as_bytes().to_vec(), domain),
            None => (strip_http(addr).as_bytes().to_vec(), strip_http(addr)),
        };

        input.extend_from_slice(account.as_bytes());
        input.extend_from_slice(password.as_bytes());

        let mut hasher = Sha256::new();
        hasher.update(&input);
        let password = hasher.finalize().to_vec();

        let decoded_invite_token = Bytes::copy_from_slice(&b64.decode(invite_code)?[..]);

        let (state, registration_start_req) = AuthClient::registration_start_req(
            account.as_bytes(),
            &password,
            Some(decoded_invite_token),
        )?;

        tracing::info!("registration starting...");
        let registration_start_res = client
            .put(format!("{addr}/registration_start"))
            .body(compress_zstd(&registration_start_req[..])?)
            .header("Content-Encoding", "zstd")
            .send()
            .await?
            .bytes()
            .await?;

        let (private_key, registration_finish_req) = AuthClient::registration_finish_req(
            account.as_bytes(),
            &password,
            &state,
            &registration_start_res,
        )?;

        tracing::info!("finishing registration...");
        let registration_finish_res = client
            .put(format!("{addr}/registration_finish"))
            .body(compress_zstd(&registration_finish_req[..])?)
            .header("Content-Encoding", "zstd")
            .send()
            .await?
            .bytes()
            .await?;

        tracing::info!("registration finished.");

        let (totp, recovery_codes_str) = AuthClient::decrypt_totp_mfa(
            registration_finish_res,
            private_key,
            domain.into(),
            account.into(),
        )?;

        Ok((totp, recovery_codes_str))
    }

    /// log in to deployment server
    #[instrument(skip(password, mfa_code), err)]
    pub async fn login(
        addr: &str,
        account: &str,
        password: &str,
        mfa_code: &str,
        danger_accept_invalid_certs: bool,
        domain: Option<&str>,
    ) -> Result<(), Box<dyn Error>> {
        let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

        if danger_accept_invalid_certs {
            client_builder = client_builder.danger_accept_invalid_certs(true)
        }

        let client = client_builder.build()?;

        let (mut input, domain) = match domain {
            Some(domain) => (domain.as_bytes().to_vec(), domain),
            None => (strip_http(addr).as_bytes().to_vec(), strip_http(addr)),
        };
        input.extend_from_slice(account.as_bytes());

        let mut password_input = input.clone();
        password_input.extend_from_slice(password.as_bytes());

        let mut mfa_input = input.clone();
        mfa_input.extend_from_slice(mfa_code.as_bytes());

        let mut hasher = Sha256::new();
        hasher.update(&password_input);
        let password = hasher.finalize().to_vec();

        let mut hasher = Sha256::new();
        hasher.update(&mfa_input);
        let mfa_code = hasher.finalize().to_vec();

        let signing_key: SigningKey = SigningKey::generate(&mut OsRng);
        let verifying_key = signing_key.verifying_key();

        let (state, login_start_req) = AuthClient::login_start_req(account.as_bytes(), &password)?;

        tracing::info!("login starting...");
        let login_start_res = client
            .put(format!("{addr}/login_start"))
            .body(compress_zstd(&login_start_req[..])?)
            .header("Content-Encoding", "zstd")
            .send()
            .await?
            .bytes()
            .await?;

        let (login_finish_req, session_key) = AuthClient::login_finish_req(
            account.as_bytes(),
            &password,
            &mfa_code,
            &state,
            &login_start_res,
            Some(verifying_key.as_bytes()),
        )?;

        tracing::info!("finishing login...");
        let login_finish_res = client
            .put(format!("{addr}/login_finish"))
            .body(compress_zstd(&login_finish_req[..])?)
            .header("Content-Encoding", "zstd")
            .send()
            .await?
            .bytes()
            .await?;

        tracing::info!("login finished.");
        let refresh_token = AuthClient::decrypt_token(login_finish_res, &session_key)?;

        tracing::info!("writing refresh token to ./.ordinary/clients...");

        let client_dir = Path::new(".ordinary").join("clients").join(domain);
        std::fs::create_dir_all(&client_dir)?;

        std::fs::write(client_dir.join("refresh_token"), refresh_token)?;
        std::fs::write(client_dir.join("signing_key"), signing_key.as_bytes())?;

        let access_token_path = client_dir.join("access_token");

        if std::fs::read(&access_token_path).is_ok() {
            std::fs::remove_file(access_token_path)?;
        }

        tracing::info!("logged in.");

        Ok(())
    }

    /// get access token for deployment server
    async fn get_access(
        addr: &str,
        danger_accept_invalid_certs: bool,
        domain: Option<&str>,
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        tracing::info!("checking for access token...");

        let domain = match domain {
            Some(domain) => domain,
            None => strip_http(addr),
        };

        let client_dir = Path::new(".ordinary").join("clients").join(domain);

        let access_token = std::fs::read(client_dir.join("access_token"));

        let signing_key_bytes: [u8; 32] =
            match std::fs::read(client_dir.join("signing_key"))?.try_into() {
                Ok(v) => v,
                Err(_) => return Err("failed to convert".into()),
            };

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

            let exp = match SystemTime::now().checked_add(Duration::from_secs(3)) {
                Some(v) => v,
                None => return Err("failed to add".into()),
            }
            .duration_since(SystemTime::UNIX_EPOCH)?
            .as_secs() as u32;

            refresh_token.put_u32(exp);

            let mut signing_key: SigningKey = SigningKey::from_bytes(&signing_key_bytes);

            let signature = signing_key.sign(&refresh_token[..]);

            refresh_token.put(&signature.to_bytes()[..]);

            let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

            if danger_accept_invalid_certs {
                client_builder = client_builder.danger_accept_invalid_certs(true)
            }

            let client = client_builder.build()?;

            let req = AuthClient::access_get_req(&refresh_token);

            let access_token = client
                .put(format!("{addr}/access_get"))
                .body(compress_zstd(&req[..])?)
                .header("Content-Encoding", "zstd")
                .send()
                .await?
                .bytes()
                .await?;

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

        let exp = match SystemTime::now().checked_add(Duration::from_secs(3)) {
            Some(v) => v,
            None => return Err("failed to add".into()),
        }
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_secs() as u32;

        access_token.put_u32(exp);

        let mut signing_key: SigningKey = SigningKey::from_bytes(&signing_key_bytes);

        let signature = signing_key.sign(&access_token[..]);

        access_token.put(&signature.to_bytes()[..]);

        Ok(access_token.into())
    }

    /// deploy app to a deployment server
    #[instrument(err)]
    pub async fn deploy(
        addr: &str,
        proj_path: &str,
        danger_accept_invalid_certs: bool,
        domain: Option<&str>,
    ) -> Result<u16, Box<dyn Error>> {
        let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

        if danger_accept_invalid_certs {
            client_builder = client_builder.danger_accept_invalid_certs(true)
        }

        let client = client_builder.build()?;

        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let access_token = Self::get_access(addr, danger_accept_invalid_certs, domain).await?;

        tracing::info!("deploying app...");

        let res = client
            .put(format!("{addr}/app_deploy"))
            .body(compress_zstd(config_json.as_bytes())?)
            .header("Content-Encoding", "zstd")
            .header(
                "Authorization",
                format!("Ordinary {}", b64.encode(access_token)),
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
            Err(format!("response is not a port number. status: {}", deploy_status).into())
        }
    }

    /// patch app config on deployment server
    #[instrument(err)]
    pub async fn patch(
        addr: &str,
        proj_path: &str,
        danger_accept_invalid_certs: bool,
        domain: Option<&str>,
    ) -> Result<u16, Box<dyn Error>> {
        let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

        if danger_accept_invalid_certs {
            client_builder = client_builder.danger_accept_invalid_certs(true)
        }

        let client = client_builder.build()?;

        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let access_token = Self::get_access(addr, danger_accept_invalid_certs, domain).await?;

        tracing::info!("patching app...");
        let patch_res = client
            .put(format!("{addr}/app_patch"))
            .body(compress_zstd(config_json.as_bytes())?)
            .header("Content-Encoding", "zstd")
            .header(
                "Authorization",
                format!("Ordinary {}", b64.encode(access_token)),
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
    #[instrument(err)]
    pub async fn kill(
        addr: &str,
        proj_path: &str,
        danger_accept_invalid_certs: bool,
        domain: Option<&str>,
    ) -> Result<(), Box<dyn Error>> {
        let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

        if danger_accept_invalid_certs {
            client_builder = client_builder.danger_accept_invalid_certs(true)
        }

        let client = client_builder.build()?;

        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        let access_token = Self::get_access(addr, danger_accept_invalid_certs, domain).await?;

        tracing::info!("killing app...");
        client
            .put(format!("{addr}/app_kill/{}", config.domain))
            .body(compress_zstd(config_json.as_bytes())?)
            .header("Content-Encoding", "zstd")
            .header(
                "Authorization",
                format!("Ordinary {}", b64.encode(access_token)),
            )
            .header("Content-Type", "application/json")
            .send()
            .await?
            .bytes()
            .await?;

        tracing::info!("app killed.");

        Ok(())
    }

    /// list accounts for an instance
    #[instrument(err)]
    pub async fn admin_accounts_list(
        addr: &str,
        proj_path: Option<&str>,
        danger_accept_invalid_certs: bool,
        domain: Option<&str>,
    ) -> Result<String, Box<dyn Error>> {
        let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

        if danger_accept_invalid_certs {
            client_builder = client_builder.danger_accept_invalid_certs(true)
        }

        let client = client_builder.build()?;

        let config = match proj_path {
            Some(proj_path) => {
                let path = Path::new(proj_path).join("ordinary.json");
                let config_json = read_to_string(path)?;

                let config: AppConfig = serde_json::from_str(&config_json)?;

                Some(config)
            }
            None => None,
        };

        let access_token = Self::get_access(addr, danger_accept_invalid_certs, domain).await?;

        tracing::info!("fetching...");
        let res = client
            .get(format!(
                "{addr}/admin_accounts_list{}",
                match config {
                    Some(config) => format!("/{}", config.domain),
                    None => String::new(),
                }
            ))
            .header(
                "Authorization",
                format!("Ordinary {}", b64.encode(access_token)),
            )
            .send()
            .await?
            .bytes()
            .await?;

        let root = flexbuffers::Reader::get_root(&res[..])?;

        let mut out = vec![];

        for account in root.as_vector().iter() {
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

            for claim_field in &admin_account_claims() {
                let json_val = flexbuffer_reader_to_json(
                    &claim_field.kind,
                    account.as_vector().idx(claim_field.idx as usize),
                )?;
                account_out.push(json_val);
            }

            out.push(account_out);
        }

        tracing::info!("done.");

        Ok(serde_json::to_string(&out)?)
    }

    /// list accounts for an app
    #[instrument(err)]
    pub async fn app_accounts_list(
        addr: &str,
        proj_path: &str,
        danger_accept_invalid_certs: bool,
        domain: Option<&str>,
    ) -> Result<String, Box<dyn Error>> {
        let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

        if danger_accept_invalid_certs {
            client_builder = client_builder.danger_accept_invalid_certs(true)
        }

        let client = client_builder.build()?;

        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        let access_token = Self::get_access(addr, danger_accept_invalid_certs, domain).await?;

        tracing::info!("fetching...");
        let res = client
            .get(format!("{addr}/app_accounts_list/{}", config.domain))
            .header(
                "Authorization",
                format!("Ordinary {}", b64.encode(access_token)),
            )
            .send()
            .await?
            .bytes()
            .await?;

        let root = flexbuffers::Reader::get_root(&res[..])?;

        let mut out = vec![];

        for account in root.as_vector().iter() {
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
                        account.as_vector().idx(claim_field.idx as usize),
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
    #[instrument(err)]
    pub async fn items_list(
        addr: &str,
        proj_path: &str,
        model_idx: u8,
        danger_accept_invalid_certs: bool,
        domain: Option<&str>,
    ) -> Result<String, Box<dyn Error>> {
        let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

        if danger_accept_invalid_certs {
            client_builder = client_builder.danger_accept_invalid_certs(true)
        }

        let client = client_builder.build()?;

        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        let access_token = Self::get_access(addr, danger_accept_invalid_certs, domain).await?;

        tracing::info!("fetching...");
        let res = client
            .get(format!(
                "{addr}/app_items_list/{}/{}",
                config.domain, model_idx
            ))
            .header(
                "Authorization",
                format!("Ordinary {}", b64.encode(access_token)),
            )
            .send()
            .await?
            .bytes()
            .await?;

        if !res.is_empty() {
            let root = flexbuffers::Reader::get_root(&res[..])?;

            let mut out = vec![];

            if let Some(models) = &config.models
                && let Some(model) = models.iter().find(|m| m.idx == model_idx)
            {
                for item in root.as_vector().iter() {
                    let mut item_out = vec![];

                    for field in &model.fields {
                        let json_val = flexbuffer_reader_to_json(
                            &field.kind,
                            item.as_vector().idx(field.idx as usize),
                        )?;
                        item_out.push(json_val);
                    }

                    out.push(item_out);
                }
            }

            tracing::info!("done.");

            Ok(serde_json::to_string(&out)?)
        } else {
            let vec: Vec<u8> = vec![];
            Ok(serde_json::to_string(&vec)?)
        }
    }

    /// write a single asset
    #[instrument(err)]
    pub async fn write(
        addr: &str,
        proj_path: &str,
        asset_path: &str,
        danger_accept_invalid_certs: bool,
        domain: Option<&str>,
    ) -> Result<(), Box<dyn Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        if let Some(assets) = config.assets {
            let path = Path::new(proj_path).join(assets.dir_path).join(asset_path);

            let content =
                if assets.minify_css == Some(true) && path.extension() == Some(OsStr::new("css")) {
                    let path = Path::new(proj_path)
                        .join(".ordinary")
                        .join("gen")
                        .join("assets")
                        .join(asset_path);
                    std::fs::read(path)?
                } else {
                    std::fs::read(path)?
                };

            let access_token = Self::get_access(addr, danger_accept_invalid_certs, domain).await?;
            let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

            if danger_accept_invalid_certs {
                client_builder = client_builder.danger_accept_invalid_certs(true)
            }

            let client = client_builder.build()?;

            tracing::info!("writing {} to {}...", asset_path, config.domain);
            client
                .put(format!(
                    "{addr}/assets_write/{}/{}",
                    config.domain, asset_path
                ))
                .body(compress_zstd(&content[..])?)
                .header("Content-Encoding", "zstd")
                .header(
                    "Authorization",
                    format!("Ordinary {}", b64.encode(access_token)),
                )
                .send()
                .await?
                .bytes()
                .await?;

            tracing::info!("write complete.")
        }

        Ok(())
    }

    /// write all assets in assets dir_path
    #[instrument(err)]
    pub async fn write_all(
        addr: &str,
        proj_path: &str,
        danger_accept_invalid_certs: bool,
        domain: Option<&str>,
    ) -> Result<(), Box<dyn Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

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
                        {
                            let real_path = Path::new(proj_path)
                                .join(".ordinary")
                                .join("gen")
                                .join("assets")
                                .join(path);
                            paths.push((path.to_string(), real_path))
                        } else {
                            paths.push((path.to_string(), entry.path().clone()))
                        };
                    }
                }
            })?;

            let access_token = Self::get_access(addr, danger_accept_invalid_certs, domain).await?;

            let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

            if danger_accept_invalid_certs {
                client_builder = client_builder.danger_accept_invalid_certs(true)
            }

            let client = client_builder.build()?;

            let paths = Arc::clone(&paths);
            let paths = paths.lock().clone();

            for (path, file_path) in paths {
                let content = std::fs::read(file_path)?;

                tracing::info!("writing {} to {}...", path, config.domain);
                client
                    .put(format!("{addr}/assets_write/{}/{}", config.domain, path))
                    .body(compress_zstd(&content[..])?)
                    .header("Content-Encoding", "zstd")
                    .header(
                        "Authorization",
                        format!("Ordinary {}", b64.encode(&access_token)),
                    )
                    .send()
                    .await?
                    .bytes()
                    .await?;

                tracing::info!("all assets written.");
            }
        }

        Ok(())
    }

    async fn write_frontend_assets(
        addr: &str,
        proj_path: &str,
        app_domain: &str,
        version: &str,
        access_token: &Vec<u8>,
        danger_accept_invalid_certs: bool,
    ) -> Result<(), Box<dyn Error>> {
        let core_js = read_to_string(Path::new(proj_path).join(".ordinary/gen/client/js/core.js"))?
            .replace("{{ version }}", version)
            .as_bytes()
            .to_vec();
        let js_client_js =
            read_to_string(Path::new(proj_path).join(".ordinary/gen/client/js/client.js"))?
                .replace("{{ version }}", version)
                .as_bytes()
                .to_vec();
        let client_js =
            read_to_string(Path::new(proj_path).join(".ordinary/gen/client/wasm/client.js"))?
                .replace("{{ version }}", version)
                .as_bytes()
                .to_vec();
        let client_wasm = std::fs::read(
            Path::new(proj_path).join(".ordinary/gen/client/wasm/client_bg_opt.wasm"),
        )?;

        let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

        if danger_accept_invalid_certs {
            client_builder = client_builder.danger_accept_invalid_certs(true)
        }

        let client = client_builder.build()?;

        tracing::info!("writing {}/js/core.js to assets...", version);
        client
            .put(format!(
                "{addr}/assets_write/{}/{}/js/core.js",
                strip_http(app_domain),
                version,
            ))
            .body(compress_zstd(&core_js[..])?)
            .header("Content-Encoding", "zstd")
            .header(
                "Authorization",
                format!("Ordinary {}", b64.encode(access_token)),
            )
            .send()
            .await?
            .bytes()
            .await?;
        tracing::info!("{}/js/core.js written to assets.", version);

        tracing::info!("writing {}/js/client.js to assets...", version);
        client
            .put(format!(
                "{addr}/assets_write/{}/{}/js/client.js",
                strip_http(app_domain),
                version,
            ))
            .body(compress_zstd(&js_client_js[..])?)
            .header("Content-Encoding", "zstd")
            .header(
                "Authorization",
                format!("Ordinary {}", b64.encode(access_token)),
            )
            .send()
            .await?
            .bytes()
            .await?;
        tracing::info!("{}/js/client.js written to assets.", version);

        tracing::info!("writing {}/wasm/client.js to assets...", version);
        client
            .put(format!(
                "{addr}/assets_write/{}/{}/wasm/client.js",
                strip_http(app_domain),
                version
            ))
            .body(compress_zstd(&client_js[..])?)
            .header("Content-Encoding", "zstd")
            .header(
                "Authorization",
                format!("Ordinary {}", b64.encode(access_token)),
            )
            .send()
            .await?
            .bytes()
            .await?;
        tracing::info!("{}/wasm/client.js written to assets.", version);

        tracing::info!("writing {}/wasm/client_bg.wasm to assets...", version);
        client
            .put(format!(
                "{addr}/assets_write/{}/{}/wasm/client_bg.wasm",
                strip_http(app_domain),
                version,
            ))
            .body(compress_zstd(&client_wasm[..])?)
            .header("Content-Encoding", "zstd")
            .header(
                "Authorization",
                format!("Ordinary {}", b64.encode(access_token)),
            )
            .send()
            .await?
            .bytes()
            .await?;
        tracing::info!("{}/wasm/client_bg.wasm written to assets.", version);

        Ok(())
    }

    /// upload a single template
    #[instrument(err)]
    pub async fn upload(
        addr: &str,
        proj_path: &str,
        template_name: &str,
        danger_accept_invalid_certs: bool,
        domain: Option<&str>,
    ) -> Result<(), Box<dyn Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        if let Some(templates) = config.templates {
            let access_token = Self::get_access(addr, danger_accept_invalid_certs, domain).await?;

            Self::write_frontend_assets(
                addr,
                proj_path,
                &config.domain,
                &config.version,
                &access_token,
                danger_accept_invalid_certs,
            )
            .await?;

            let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

            if danger_accept_invalid_certs {
                client_builder = client_builder.danger_accept_invalid_certs(true)
            }

            let client = client_builder.build()?;

            for template in templates {
                if template.name == template_name {
                    let bin_path = Path::new(proj_path)
                        .join(".ordinary/gen/server")
                        .join(&template.name)
                        .join("target/wasm32-wasip1/release/template.wasm");

                    let template_bytes = std::fs::read(bin_path)?;

                    tracing::info!(
                        "uploading template '{}' to {} with idx {}...",
                        template.name,
                        config.domain,
                        template.idx
                    );
                    client
                        .put(format!(
                            "{addr}/template_upload/{}/{}",
                            config.domain, template.idx
                        ))
                        .body(compress_zstd(&template_bytes[..])?)
                        .header("Content-Encoding", "zstd")
                        .header(
                            "Authorization",
                            format!("Ordinary {}", b64.encode(&access_token)),
                        )
                        .send()
                        .await?
                        .bytes()
                        .await?;
                    tracing::info!("successfully uploaded template '{}'.", template.name);
                }
            }
        }

        Ok(())
    }

    /// upload all templates
    #[instrument(err)]
    pub async fn upload_all(
        addr: &str,
        proj_path: &str,
        danger_accept_invalid_certs: bool,
        domain: Option<&str>,
    ) -> Result<(), Box<dyn Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        if let Some(templates) = config.templates {
            let access_token = Self::get_access(addr, danger_accept_invalid_certs, domain).await?;

            Self::write_frontend_assets(
                addr,
                proj_path,
                &config.domain,
                &config.version,
                &access_token,
                danger_accept_invalid_certs,
            )
            .await?;

            let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

            if danger_accept_invalid_certs {
                client_builder = client_builder.danger_accept_invalid_certs(true)
            }

            let client = client_builder.build()?;

            for template in templates {
                let bin_path = Path::new(proj_path)
                    .join(".ordinary/gen/server")
                    .join(&template.name)
                    .join("target/wasm32-wasip1/release/template.wasm");

                let template_bytes = std::fs::read(bin_path)?;

                tracing::info!(
                    "uploading template '{}' to {} with idx {}...",
                    template.name,
                    config.domain,
                    template.idx
                );
                client
                    .put(format!(
                        "{addr}/template_upload/{}/{}",
                        config.domain, template.idx
                    ))
                    .body(compress_zstd(&template_bytes[..])?)
                    .header("Content-Encoding", "zstd")
                    .header(
                        "Authorization",
                        format!("Ordinary {}", b64.encode(&access_token)),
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
    #[instrument(err)]
    pub async fn install(
        addr: &str,
        proj_path: &str,
        action_name: &str,
        danger_accept_invalid_certs: bool,
        domain: Option<&str>,
    ) -> Result<(), Box<dyn Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        if let Some(actions) = config.actions {
            let access_token = Self::get_access(addr, danger_accept_invalid_certs, domain).await?;

            Self::write_frontend_assets(
                addr,
                proj_path,
                &config.domain,
                &config.version,
                &access_token,
                danger_accept_invalid_certs,
            )
            .await?;

            let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

            if danger_accept_invalid_certs {
                client_builder = client_builder.danger_accept_invalid_certs(true)
            }

            let client = client_builder.build()?;

            for action in actions {
                if action.name == action_name {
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
                        .put(format!(
                            "{addr}/action_install/{}/{}",
                            config.domain, action.idx
                        ))
                        .body(compress_zstd(&action_bytes[..])?)
                        .header("Content-Encoding", "zstd")
                        .header(
                            "Authorization",
                            format!("Ordinary {}", b64.encode(&access_token)),
                        )
                        .send()
                        .await?
                        .bytes()
                        .await?;

                    tracing::info!("successfully installed action '{}'.", action.name);
                }
            }
        }

        Ok(())
    }

    /// install all actions
    #[instrument(err)]
    pub async fn install_all(
        addr: &str,
        proj_path: &str,
        danger_accept_invalid_certs: bool,
        domain: Option<&str>,
    ) -> Result<(), Box<dyn Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        if let Some(actions) = config.actions {
            let access_token = Self::get_access(addr, danger_accept_invalid_certs, domain).await?;

            Self::write_frontend_assets(
                addr,
                proj_path,
                &config.domain,
                &config.version,
                &access_token,
                danger_accept_invalid_certs,
            )
            .await?;

            let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

            if danger_accept_invalid_certs {
                client_builder = client_builder.danger_accept_invalid_certs(true)
            }

            let client = client_builder.build()?;

            for action in actions {
                let bin_path = Path::new(proj_path)
                    .join(&action.dir_path)
                    .join("target/wasm32-wasip1/release/action.wasm");

                let action_bytes = std::fs::read(bin_path)?;

                tracing::info!(
                    "installing action '{}' to {} with idx {}...",
                    action.name,
                    config.domain,
                    action.idx
                );
                client
                    .put(format!(
                        "{addr}/action_install/{}/{}",
                        config.domain, action.idx
                    ))
                    .body(compress_zstd(&action_bytes[..])?)
                    .header("Content-Encoding", "zstd")
                    .header(
                        "Authorization",
                        format!("Ordinary {}", b64.encode(&access_token)),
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

    #[instrument(err)]
    pub async fn update(
        addr: &str,
        proj_path: &str,
        danger_accept_invalid_certs: bool,
        domain: Option<&str>,
    ) -> Result<(), Box<dyn Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        if let Some(content) = config.content {
            let content_path = Path::new(proj_path).join(content.file_path);
            let content_json = read_to_string(content_path)?;

            // todo: do validations down here too, to limit the work the server has to do

            let access_token = Self::get_access(addr, danger_accept_invalid_certs, domain).await?;
            let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

            if danger_accept_invalid_certs {
                client_builder = client_builder.danger_accept_invalid_certs(true)
            }

            let client = client_builder.build()?;

            tracing::info!("updating content on deployment server...");
            client
                .put(format!("{addr}/content_update/{}", config.domain))
                .body(compress_zstd(content_json.as_bytes())?)
                .header("Content-Encoding", "zstd")
                .header(
                    "Authorization",
                    format!("Ordinary {}", b64.encode(&access_token)),
                )
                .send()
                .await?
                .bytes()
                .await?;
        }

        tracing::info!("content updated.");

        Ok(())
    }

    #[instrument(err)]
    pub async fn app_logs(
        addr: &str,
        proj_path: &str,
        query: &str,
        format: &str,
        limit: &Option<usize>,
        danger_accept_invalid_certs: bool,
        domain: Option<&str>,
    ) -> Result<String, Box<dyn Error>> {
        tracing::info!("fetching logs...");

        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        let access_token = Self::get_access(addr, danger_accept_invalid_certs, domain).await?;
        let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

        if danger_accept_invalid_certs {
            client_builder = client_builder.danger_accept_invalid_certs(true)
        }

        let client = client_builder.build()?;

        let mut params = vec![("query", query.to_string()), ("format", format.to_string())];

        if let Some(limit) = limit {
            params.push(("limit", limit.to_string()));
        }

        let logs_json = client
            .get(format!("{addr}/logs/{}", config.domain))
            .query(&params)
            .header(
                "Authorization",
                format!("Ordinary {}", b64.encode(&access_token)),
            )
            .send()
            .await?
            .text()
            .await?;

        tracing::info!("logs fetched.");
        Ok(logs_json)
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
