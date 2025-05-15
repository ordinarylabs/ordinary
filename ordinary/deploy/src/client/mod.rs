use base64::{Engine, engine::general_purpose::STANDARD as b64};
use skyhook::AppConfig;
use std::fs::DirEntry;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::{fs::read_to_string, path::Path};

use cbwaw::AuthClient;

pub struct AdminClient {}

impl AdminClient {
    pub async fn login(
        domain: &str,
        username: &str,
        password: &str,
        mfa_code: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let client = reqwest::Client::new();

        let (state, login_start_req) =
            AuthClient::login_start_req(username.as_bytes(), password.as_bytes())?;
        let login_start_res = client
            .put(format!("{domain}/login_start"))
            .body(login_start_req)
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
        let login_finish_res = client
            .put(format!("{domain}/login_finish"))
            .body(login_finish_req)
            .send()
            .await?
            .bytes()
            .await?;

        let refresh_token = AuthClient::decrypt_token(login_finish_res, &session_key)?;

        std::fs::create_dir_all(format!("./.ordinary/clients/{}", domain))?;
        std::fs::write(
            format!("./.ordinary/clients/{}/refresh_token", domain),
            refresh_token,
        )?;

        Ok(())
    }

    async fn get_access(domain: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        if let Ok(access_token) =
            std::fs::read(format!("./.ordinary/clients/{}/access_token", domain))
        {
            // todo: check if access token expired
            if true {
                let refresh_token =
                    std::fs::read(format!("./.ordinary/clients/{}/refresh_token", domain))?;

                // todo: check if refresh is expired
                if false {
                    return Err("expired refresh token. login again".into());
                }

                let client = reqwest::Client::new();

                let req = AuthClient::access_get_req(&refresh_token);

                let access_token = client
                    .put(format!("{domain}/access_get"))
                    .body(req)
                    .send()
                    .await?
                    .bytes()
                    .await?;

                std::fs::write(
                    format!("./.ordinary/clients/{}/access_token", domain),
                    &access_token,
                )?;

                return Ok(access_token.to_vec());
            } else {
                return Ok(access_token);
            }
        }

        let refresh_token = std::fs::read(format!("./.ordinary/clients/{}/refresh_token", domain))?;

        // todo: check if refresh is expired
        if false {
            return Err("expired refresh token. login again".into());
        }

        let client = reqwest::Client::new();

        let req = AuthClient::access_get_req(&refresh_token);

        let access_token = client
            .put(format!("{domain}/access_get"))
            .body(req)
            .send()
            .await?
            .bytes()
            .await?;

        std::fs::write(
            format!("./.ordinary/clients/{}/access_token", domain),
            &access_token,
        )?;

        Ok(access_token.to_vec())
    }

    pub async fn build(proj_path: &str) -> Result<(), Box<dyn std::error::Error>> {
        skyhook::cmd::build(proj_path)?;

        Ok(())
    }

    pub async fn deploy(domain: &str, proj_path: &str) -> Result<u16, Box<dyn std::error::Error>> {
        let client = reqwest::Client::new();

        let path = Path::new(proj_path).join("ordinary.toml");
        let config_toml = read_to_string(path)?;

        let access_token = Self::get_access(domain).await?;

        let deploy_res = client
            .put(format!("{domain}/app_deploy"))
            .body(config_toml)
            .header("authorization", b64.encode(access_token))
            .send()
            .await?
            .bytes()
            .await?;

        if deploy_res.len() == 2 {
            let port = u16::from_be_bytes([deploy_res[0], deploy_res[1]]);

            Ok(port)
        } else {
            Err("response is not port number".into())
        }
    }

    /// write a single asset
    pub async fn write(
        domain: &str,
        proj_path: &str,
        asset_path: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let path = Path::new(proj_path).join("ordinary.toml");
        let config_toml = read_to_string(path)?;

        let config: AppConfig = toml::from_str(&config_toml)?;

        if let Some(assets) = config.assets {
            let path = Path::new(proj_path).join(assets.dir_path).join(asset_path);

            let content = std::fs::read(path)?;

            let access_token = Self::get_access(domain).await?;
            let client = reqwest::Client::new();

            client
                .put(format!(
                    "{domain}/assets_write/{}/{}",
                    config.domain, asset_path
                ))
                .body(content)
                .header("authorization", b64.encode(access_token))
                .send()
                .await?
                .bytes()
                .await?;
        }

        Ok(())
    }

    /// write all assets in assets dir_path
    pub async fn write_all(
        domain: &str,
        proj_path: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let path = Path::new(proj_path).join("ordinary.toml");
        let config_toml = read_to_string(path)?;

        let config: AppConfig = toml::from_str(&config_toml)?;

        let paths: Arc<Mutex<Vec<(String, PathBuf)>>> = Arc::new(Mutex::new(vec![]));

        if let Some(assets) = config.assets {
            let parent_path = Path::new(proj_path).join(assets.dir_path);

            traverse(&parent_path, &|entry| {
                if let Ok(path) = entry.path().strip_prefix(&parent_path) {
                    if let Some(path) = path.to_str() {
                        let paths = Arc::clone(&paths);
                        let mut paths = paths.lock().unwrap();

                        paths.push((path.to_string(), entry.path().clone()))
                    }
                }
            })?;
        }

        let access_token = Self::get_access(domain).await?;

        let client = reqwest::Client::new();

        let paths = Arc::clone(&paths);
        let paths = paths.lock().unwrap().clone();

        for (path, file_path) in paths {
            let content = std::fs::read(file_path)?;

            client
                .put(format!("{domain}/assets_write/{}/{}", config.domain, path))
                .body(content)
                .header("authorization", b64.encode(&access_token))
                .send()
                .await?
                .bytes()
                .await?;
        }

        Ok(())
    }

    pub async fn upload(
        domain: &str,
        proj_path: &str,
        template_name: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let path = Path::new(proj_path).join("ordinary.toml");
        let config_toml = read_to_string(path)?;

        let config: AppConfig = toml::from_str(&config_toml)?;

        if let Some(templates) = config.templates {
            let client_js =
                std::fs::read(Path::new(proj_path).join(".ordinary/gen/client/wasm/client.js"))?;
            let client_wasm = std::fs::read(
                Path::new(proj_path).join(".ordinary/gen/client/wasm/client_bg.wasm"),
            )?;

            let access_token = Self::get_access(domain).await?;

            let client = reqwest::Client::new();

            client
                .put(format!(
                    "{domain}/assets_write/{}/wasm/client.js",
                    config.domain
                ))
                .body(client_js)
                .header("authorization", b64.encode(&access_token))
                .send()
                .await?
                .bytes()
                .await?;

            client
                .put(format!(
                    "{domain}/assets_write/{}/wasm/client_bg.wasm",
                    config.domain
                ))
                .body(client_wasm)
                .header("authorization", b64.encode(&access_token))
                .send()
                .await?
                .bytes()
                .await?;

            // todo: this should be based on an idx property
            for (i, template) in templates.iter().enumerate() {
                if template.name == template_name {
                    let bin_path = Path::new(proj_path)
                        .join(".ordinary/gen/server")
                        .join(&template.name)
                        .join("target/wasm32-wasip1/release/template.wasm");

                    let template_bytes = std::fs::read(bin_path)?;

                    client
                        .put(format!("{domain}/template_upload/{}/{}", config.domain, i,))
                        .body(template_bytes)
                        .header("authorization", b64.encode(&access_token))
                        .send()
                        .await?
                        .bytes()
                        .await?;
                }
            }
        }

        Ok(())
    }

    pub async fn upload_all(
        domain: &str,
        proj_path: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let path = Path::new(proj_path).join("ordinary.toml");
        let config_toml = read_to_string(path)?;

        let config: AppConfig = toml::from_str(&config_toml)?;

        if let Some(templates) = config.templates {
            let client_js =
                std::fs::read(Path::new(proj_path).join(".ordinary/gen/client/wasm/client.js"))?;
            let client_wasm = std::fs::read(
                Path::new(proj_path).join(".ordinary/gen/client/wasm/client_bg.wasm"),
            )?;

            let access_token = Self::get_access(domain).await?;

            let client = reqwest::Client::new();

            client
                .put(format!(
                    "{domain}/assets_write/{}/wasm/client.js",
                    config.domain
                ))
                .body(client_js)
                .header("authorization", b64.encode(&access_token))
                .send()
                .await?
                .bytes()
                .await?;

            client
                .put(format!(
                    "{domain}/assets_write/{}/wasm/client_bg.wasm",
                    config.domain
                ))
                .body(client_wasm)
                .header("authorization", b64.encode(&access_token))
                .send()
                .await?
                .bytes()
                .await?;

            // todo: this should be based on an idx property
            for (i, template) in templates.iter().enumerate() {
                let bin_path = Path::new(proj_path)
                    .join(".ordinary/gen/server")
                    .join(&template.name)
                    .join("target/wasm32-wasip1/release/template.wasm");

                let template_bytes = std::fs::read(bin_path)?;

                client
                    .put(format!("{domain}/template_upload/{}/{}", config.domain, i,))
                    .body(template_bytes)
                    .header("authorization", b64.encode(&access_token))
                    .send()
                    .await?
                    .bytes()
                    .await?;
            }
        }

        Ok(())
    }

    pub async fn install(
        domain: &str,
        proj_path: &str,
        action_name: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let path = Path::new(proj_path).join("ordinary.toml");
        let config_toml = read_to_string(path)?;

        let config: AppConfig = toml::from_str(&config_toml)?;

        if let Some(actions) = config.actions {
            let client_js =
                std::fs::read(Path::new(proj_path).join(".ordinary/gen/client/wasm/client.js"))?;
            let client_wasm = std::fs::read(
                Path::new(proj_path).join(".ordinary/gen/client/wasm/client_bg.wasm"),
            )?;

            let access_token = Self::get_access(domain).await?;

            let client = reqwest::Client::new();

            client
                .put(format!(
                    "{domain}/assets_write/{}/wasm/client.js",
                    config.domain
                ))
                .body(client_js)
                .header("authorization", b64.encode(&access_token))
                .send()
                .await?
                .bytes()
                .await?;

            client
                .put(format!(
                    "{domain}/assets_write/{}/wasm/client_bg.wasm",
                    config.domain
                ))
                .body(client_wasm)
                .header("authorization", b64.encode(&access_token))
                .send()
                .await?
                .bytes()
                .await?;

            // todo: this should be based on an idx property
            for (i, action) in actions.iter().enumerate() {
                if action.name == action_name {
                    let bin_path = Path::new(proj_path)
                        .join(&action.dir_path)
                        .join("target/wasm32-wasip1/release/action.wasm");

                    println!("{:?}, {}", bin_path, bin_path.exists());

                    let action_bytes = std::fs::read(bin_path)?;

                    client
                        .put(format!("{domain}/action_install/{}/{}", config.domain, i,))
                        .body(action_bytes)
                        .header("authorization", b64.encode(&access_token))
                        .send()
                        .await?
                        .bytes()
                        .await?;
                }
            }
        }

        Ok(())
    }

    pub async fn install_all(
        domain: &str,
        proj_path: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let path = Path::new(proj_path).join("ordinary.toml");
        let config_toml = read_to_string(path)?;

        let config: AppConfig = toml::from_str(&config_toml)?;

        if let Some(actions) = config.actions {
            let client_js =
                std::fs::read(Path::new(proj_path).join(".ordinary/gen/client/wasm/client.js"))?;
            let client_wasm = std::fs::read(
                Path::new(proj_path).join(".ordinary/gen/client/wasm/client_bg.wasm"),
            )?;

            let access_token = Self::get_access(domain).await?;

            let client = reqwest::Client::new();

            client
                .put(format!(
                    "{domain}/assets_write/{}/wasm/client.js",
                    config.domain
                ))
                .body(client_js)
                .header("authorization", b64.encode(&access_token))
                .send()
                .await?
                .bytes()
                .await?;

            client
                .put(format!(
                    "{domain}/assets_write/{}/wasm/client_bg.wasm",
                    config.domain
                ))
                .body(client_wasm)
                .header("authorization", b64.encode(&access_token))
                .send()
                .await?
                .bytes()
                .await?;

            // todo: this should be based on an idx property
            for (i, action) in actions.iter().enumerate() {
                let bin_path = Path::new(proj_path)
                    .join(&action.dir_path)
                    .join("target/wasm32-wasip1/release/action.wasm");

                println!("{:?}, {}", bin_path, bin_path.exists());

                let action_bytes = std::fs::read(bin_path)?;

                client
                    .put(format!("{domain}/action_install/{}/{}", config.domain, i))
                    .body(action_bytes)
                    .header("authorization", b64.encode(&access_token))
                    .send()
                    .await?
                    .bytes()
                    .await?;
            }
        }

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
