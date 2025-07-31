use base64::{Engine, engine::general_purpose::STANDARD as b64};
use cbwaw::token::check_exp;
use configinator::AppConfig;
use notatype::flexbuffer_reader_to_json;
use serde_json::Value;
use std::error::Error;
use std::fs::DirEntry;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::{fs::read_to_string, path::Path};
use tracing::instrument;

use cbwaw::AuthClient;

/// client for admin interaction with deployment servers
pub struct AdminClient {}

fn compress_zstd(val: &[u8]) -> std::io::Result<Vec<u8>> {
    zstd::stream::encode_all(std::io::Cursor::new(val), 4)
}

fn strip_http<'a>(domain: &'a str) -> &'a str {
    if let Some(stripped) = domain.strip_prefix("https://") {
        return stripped;
    }
    if let Some(stripped) = domain.strip_prefix("http://") {
        return stripped;
    }

    return domain;
}

impl AdminClient {
    /// log in to deployment server
    #[instrument(level = "info")]
    pub async fn login(
        domain: &str,
        username: &str,
        password: &str,
        mfa_code: &str,
        danger_accept_invalid_certs: Option<bool>,
    ) -> Result<(), Box<dyn Error>> {
        let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

        if danger_accept_invalid_certs == Some(true) {
            client_builder = client_builder.danger_accept_invalid_certs(true)
        }

        let client = client_builder.build()?;

        let (state, login_start_req) =
            AuthClient::login_start_req(username.as_bytes(), password.as_bytes())?;

        tracing::info!("login starting...");
        let login_start_res = client
            .put(format!("{domain}/login_start"))
            .body(compress_zstd(&login_start_req[..])?)
            .header("Content-Encoding", "zstd")
            .send()
            .await?
            .bytes()
            .await?;

        let (login_finish_req, session_key) = AuthClient::login_finish_req(
            username.as_bytes(),
            password.as_bytes(),
            mfa_code.to_string(),
            &state,
            &login_start_res,
        )?;

        tracing::info!("finishing login...");
        let login_finish_res = client
            .put(format!("{domain}/login_finish"))
            .body(compress_zstd(&login_finish_req[..])?)
            .header("Content-Encoding", "zstd")
            .send()
            .await?
            .bytes()
            .await?;

        tracing::info!("login finished.");
        let refresh_token = AuthClient::decrypt_token(login_finish_res, &session_key)?;

        tracing::info!("writing refresh token to ./.ordinary/clients...");
        std::fs::create_dir_all(format!("./.ordinary/clients/{}", strip_http(domain)))?;
        std::fs::write(
            format!("./.ordinary/clients/{}/refresh_token", strip_http(domain)),
            refresh_token,
        )?;

        tracing::info!("logged in.");

        Ok(())
    }

    /// get access token for deployment server
    async fn get_access(
        domain: &str,
        danger_accept_invalid_certs: Option<bool>,
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        tracing::info!("checking for access token...");

        let access_token = std::fs::read(format!(
            "./.ordinary/clients/{}/access_token",
            strip_http(domain)
        ));

        if if let Ok(access_token) = &access_token {
            if access_token.len() < 4 {
                tracing::warn!("access token doesn't have expiration; fetching...");
                true
            } else {
                if check_exp(&access_token)? == false {
                    tracing::warn!("access token expired; refetching...");
                    true
                } else {
                    false
                }
            }
        } else {
            tracing::warn!("access token not present; fetching...");
            true
        } {
            let refresh_token = std::fs::read(format!(
                "./.ordinary/clients/{}/refresh_token",
                strip_http(domain)
            ))?;

            // todo: check if refresh is expired
            if false {
                return Err("expired refresh token. login again".into());
            }

            let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

            if danger_accept_invalid_certs == Some(true) {
                client_builder = client_builder.danger_accept_invalid_certs(true)
            }

            let client = client_builder.build()?;

            let req = AuthClient::access_get_req(&refresh_token);

            let access_token = client
                .put(format!("{domain}/access_get"))
                .body(compress_zstd(&req[..])?)
                .header("Content-Encoding", "zstd")
                .send()
                .await?
                .bytes()
                .await?;

            tracing::info!("writing access token to ./.ordinary/clients...");
            std::fs::write(
                format!("./.ordinary/clients/{}/access_token", strip_http(domain)),
                &access_token,
            )?;

            tracing::info!("access granted.");
            Ok(access_token.to_vec())
        } else {
            tracing::info!("access granted.");
            let token = access_token?;
            Ok(token)
        }
    }

    /// build project locally
    #[instrument(level = "info")]
    pub async fn build(proj_path: &str) -> Result<(), Box<dyn Error>> {
        tracing::info!("building project...");

        hammertime::build(proj_path, false)?;

        tracing::info!("project built.");

        Ok(())
    }

    /// deploy app to a deployment server
    #[instrument(level = "info")]
    pub async fn deploy(
        domain: &str,
        proj_path: &str,
        danger_accept_invalid_certs: Option<bool>,
    ) -> Result<u16, Box<dyn Error>> {
        let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

        if danger_accept_invalid_certs == Some(true) {
            client_builder = client_builder.danger_accept_invalid_certs(true)
        }

        let client = client_builder.build()?;

        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let access_token = Self::get_access(domain, danger_accept_invalid_certs).await?;

        tracing::info!("deploying app...");
        let deploy_res = client
            .put(format!("{domain}/app_deploy"))
            .body(compress_zstd(config_json.as_bytes())?)
            .header("Content-Encoding", "zstd")
            .header(
                "Authorization",
                format!("Ordinary {}", b64.encode(access_token)),
            )
            .send()
            .await?
            .bytes()
            .await?;

        if deploy_res.len() == 2 {
            let port = u16::from_be_bytes([deploy_res[0], deploy_res[1]]);

            tracing::info!("app deployed; running on port :{}.", port);
            Ok(port)
        } else {
            Err("response is not a port number".into())
        }
    }

    /// patch app config on deployment server
    #[instrument(level = "info")]
    pub async fn patch(
        domain: &str,
        proj_path: &str,
        danger_accept_invalid_certs: Option<bool>,
    ) -> Result<u16, Box<dyn Error>> {
        let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

        if danger_accept_invalid_certs == Some(true) {
            client_builder = client_builder.danger_accept_invalid_certs(true)
        }

        let client = client_builder.build()?;

        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let access_token = Self::get_access(domain, danger_accept_invalid_certs).await?;

        tracing::info!("patching app...");
        let patch_res = client
            .put(format!("{domain}/app_patch"))
            .body(compress_zstd(config_json.as_bytes())?)
            .header("Content-Encoding", "zstd")
            .header(
                "Authorization",
                format!("Ordinary {}", b64.encode(access_token)),
            )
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
    #[instrument(level = "info")]
    pub async fn kill(
        domain: &str,
        proj_path: &str,
        danger_accept_invalid_certs: Option<bool>,
    ) -> Result<(), Box<dyn Error>> {
        let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

        if danger_accept_invalid_certs == Some(true) {
            client_builder = client_builder.danger_accept_invalid_certs(true)
        }

        let client = client_builder.build()?;

        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        let access_token = Self::get_access(domain, danger_accept_invalid_certs).await?;

        tracing::info!("killing app...");
        client
            .put(format!("{domain}/app_kill/{}", config.domain))
            .body(compress_zstd(config_json.as_bytes())?)
            .header("Content-Encoding", "zstd")
            .header(
                "Authorization",
                format!("Ordinary {}", b64.encode(access_token)),
            )
            .send()
            .await?
            .bytes()
            .await?;

        tracing::info!("app killed.");

        Ok(())
    }

    /// list accounts for an app
    #[instrument(level = "info")]
    pub async fn accounts_list(
        domain: &str,
        proj_path: &str,
        danger_accept_invalid_certs: Option<bool>,
    ) -> Result<String, Box<dyn Error>> {
        let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

        if danger_accept_invalid_certs == Some(true) {
            client_builder = client_builder.danger_accept_invalid_certs(true)
        }

        let client = client_builder.build()?;

        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        let access_token = Self::get_access(domain, danger_accept_invalid_certs).await?;

        tracing::info!("fetching...");
        let res = client
            .get(format!("{domain}/app_accounts_list/{}", config.domain))
            .body(compress_zstd(config_json.as_bytes())?)
            .header("Content-Encoding", "zstd")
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

        for user in root.as_vector().iter() {
            let mut user_out = vec![];

            for (i, field) in user.as_vector().iter().enumerate() {
                if let Some(auth_config) = &config.auth {
                    if i != 0 {
                        if let Some(claim) = auth_config.access_token.claims.get(i - 1) {
                            let json_val = flexbuffer_reader_to_json(&claim.kind, field);
                            user_out.push(json_val);
                        }
                    } else {
                        let username_bytes = field
                            .as_vector()
                            .iter()
                            .map(|v| v.as_u8())
                            .collect::<Vec<u8>>();
                        let username = std::str::from_utf8(&username_bytes)?;
                        user_out.push(Value::from(username));
                    }
                }
            }

            tracing::warn!("{:?}", user_out);

            out.push(user_out);
        }

        tracing::info!("done.");

        Ok(serde_json::to_string(&out)?)
    }

    /// write a single asset
    #[instrument(level = "info")]
    pub async fn write(
        domain: &str,
        proj_path: &str,
        asset_path: &str,
        danger_accept_invalid_certs: Option<bool>,
    ) -> Result<(), Box<dyn Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        if let Some(assets) = config.assets {
            let path = Path::new(proj_path).join(assets.dir_path).join(asset_path);

            let content = std::fs::read(path)?;

            let access_token = Self::get_access(domain, danger_accept_invalid_certs).await?;
            let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

            if danger_accept_invalid_certs == Some(true) {
                client_builder = client_builder.danger_accept_invalid_certs(true)
            }

            let client = client_builder.build()?;

            tracing::info!("writing {} to {}...", asset_path, config.domain);
            client
                .put(format!(
                    "{domain}/assets_write/{}/{}",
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
    #[instrument(level = "info")]
    pub async fn write_all(
        domain: &str,
        proj_path: &str,
        danger_accept_invalid_certs: Option<bool>,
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
                    if path.extension().is_some() {
                        if let Some(path) = path.to_str() {
                            let paths = Arc::clone(&paths);
                            let mut paths = paths.lock().unwrap();

                            paths.push((path.to_string(), entry.path().clone()))
                        }
                    }
                }
            })?;

            let access_token = Self::get_access(domain, danger_accept_invalid_certs).await?;

            let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

            if danger_accept_invalid_certs == Some(true) {
                client_builder = client_builder.danger_accept_invalid_certs(true)
            }

            let client = client_builder.build()?;

            let paths = Arc::clone(&paths);
            let paths = paths.lock().unwrap().clone();

            for (path, file_path) in paths {
                let content = std::fs::read(file_path)?;

                tracing::info!("writing {} to {}...", path, config.domain);
                client
                    .put(format!("{domain}/assets_write/{}/{}", config.domain, path))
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
        domain: &str,
        proj_path: &str,
        app_domain: &str,
        access_token: &Vec<u8>,
        danger_accept_invalid_certs: Option<bool>,
    ) -> Result<(), Box<dyn Error>> {
        let core_js = std::fs::read(Path::new(proj_path).join(".ordinary/gen/client/js/core.js"))?;
        let js_client_js =
            std::fs::read(Path::new(proj_path).join(".ordinary/gen/client/js/client.js"))?;
        let client_js =
            std::fs::read(Path::new(proj_path).join(".ordinary/gen/client/wasm/client.js"))?;
        let client_wasm = std::fs::read(
            Path::new(proj_path).join(".ordinary/gen/client/wasm/client_bg_opt.wasm"),
        )?;

        let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

        if danger_accept_invalid_certs == Some(true) {
            client_builder = client_builder.danger_accept_invalid_certs(true)
        }

        let client = client_builder.build()?;

        tracing::info!("writing js/core.js to assets...");
        client
            .put(format!(
                "{domain}/assets_write/{}/js/core.js",
                strip_http(app_domain)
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
        tracing::info!("js/core.js written to assets.");

        tracing::info!("writing js/client.js to assets...");
        client
            .put(format!(
                "{domain}/assets_write/{}/js/client.js",
                strip_http(app_domain)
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
        tracing::info!("js/client.js written to assets.");

        tracing::info!("writing wasm/client.js to assets...");
        client
            .put(format!(
                "{domain}/assets_write/{}/wasm/client.js",
                strip_http(app_domain)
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
        tracing::info!("wasm/client.js written to assets.");

        tracing::info!("writing wasm/client_bg.wasm to assets...");
        client
            .put(format!(
                "{domain}/assets_write/{}/wasm/client_bg.wasm",
                strip_http(app_domain)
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
        tracing::info!("wasm/client_bg.wasm written to assets.");

        Ok(())
    }

    /// upload a single template
    #[instrument(level = "info")]
    pub async fn upload(
        domain: &str,
        proj_path: &str,
        template_name: &str,
        danger_accept_invalid_certs: Option<bool>,
    ) -> Result<(), Box<dyn Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        if let Some(templates) = config.templates {
            let access_token = Self::get_access(domain, danger_accept_invalid_certs).await?;

            Self::write_frontend_assets(
                domain,
                proj_path,
                &config.domain,
                &access_token,
                danger_accept_invalid_certs,
            )
            .await?;

            let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

            if danger_accept_invalid_certs == Some(true) {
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
                            "{domain}/template_upload/{}/{}",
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
    #[instrument(level = "info")]
    pub async fn upload_all(
        domain: &str,
        proj_path: &str,
        danger_accept_invalid_certs: Option<bool>,
    ) -> Result<(), Box<dyn Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        if let Some(templates) = config.templates {
            let access_token = Self::get_access(domain, danger_accept_invalid_certs).await?;

            Self::write_frontend_assets(
                domain,
                proj_path,
                &config.domain,
                &access_token,
                danger_accept_invalid_certs,
            )
            .await?;

            let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

            if danger_accept_invalid_certs == Some(true) {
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
                        "{domain}/template_upload/{}/{}",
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
    #[instrument(level = "info")]
    pub async fn install(
        domain: &str,
        proj_path: &str,
        action_name: &str,
        danger_accept_invalid_certs: Option<bool>,
    ) -> Result<(), Box<dyn Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        if let Some(actions) = config.actions {
            let access_token = Self::get_access(domain, danger_accept_invalid_certs).await?;

            Self::write_frontend_assets(
                domain,
                proj_path,
                &config.domain,
                &access_token,
                danger_accept_invalid_certs,
            )
            .await?;

            let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

            if danger_accept_invalid_certs == Some(true) {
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
                            "{domain}/action_install/{}/{}",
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
    #[instrument(level = "info")]
    pub async fn install_all(
        domain: &str,
        proj_path: &str,
        danger_accept_invalid_certs: Option<bool>,
    ) -> Result<(), Box<dyn Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        if let Some(actions) = config.actions {
            let access_token = Self::get_access(domain, danger_accept_invalid_certs).await?;

            Self::write_frontend_assets(
                domain,
                proj_path,
                &config.domain,
                &access_token,
                danger_accept_invalid_certs,
            )
            .await?;

            let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

            if danger_accept_invalid_certs == Some(true) {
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
                        "{domain}/action_install/{}/{}",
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

    #[instrument(level = "info")]
    pub async fn update(
        domain: &str,
        proj_path: &str,
        danger_accept_invalid_certs: Option<bool>,
    ) -> Result<(), Box<dyn Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        if let Some(content) = config.content {
            let content_path = Path::new(proj_path).join(content.file_path);
            let content_json = read_to_string(content_path)?;

            // todo: do validations down here too, to limit the work the server has to do

            let access_token = Self::get_access(domain, danger_accept_invalid_certs).await?;
            let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

            if danger_accept_invalid_certs == Some(true) {
                client_builder = client_builder.danger_accept_invalid_certs(true)
            }

            let client = client_builder.build()?;

            tracing::info!("updating content on deployment server...");
            client
                .put(format!("{domain}/content_update/{}", config.domain))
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

    #[instrument(level = "info")]
    pub async fn get_logs(
        domain: &str,
        proj_path: &str,
        from: &str,
        to: &str,
        danger_accept_invalid_certs: Option<bool>,
    ) -> Result<String, Box<dyn Error>> {
        tracing::info!("fetching logs...");

        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        let access_token = Self::get_access(domain, danger_accept_invalid_certs).await?;
        let mut client_builder = reqwest::Client::builder().use_rustls_tls().zstd(true);

        if danger_accept_invalid_certs == Some(true) {
            client_builder = client_builder.danger_accept_invalid_certs(true)
        }

        let client = client_builder.build()?;

        let logs_json = client
            .get(format!("{domain}/logs/{}/{}/{}", config.domain, from, to))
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
