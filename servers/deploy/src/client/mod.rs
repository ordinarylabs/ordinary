use base64::{Engine, engine::general_purpose::STANDARD as b64};
use cbwaw::token::check_exp;
use configinator::AppConfig;
use std::fs::DirEntry;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::{fs::read_to_string, path::Path};

use cbwaw::AuthClient;

/// client for admin interaction with deployment servers
pub struct AdminClient {}

impl AdminClient {
    /// log in to deployment server
    pub async fn login(
        domain: &str,
        username: &str,
        password: &str,
        mfa_code: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let client = reqwest::Client::new();

        let (state, login_start_req) =
            AuthClient::login_start_req(username.as_bytes(), password.as_bytes())?;

        println!("login starting...");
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

        println!("finishing login...");
        let login_finish_res = client
            .put(format!("{domain}/login_finish"))
            .body(login_finish_req)
            .send()
            .await?
            .bytes()
            .await?;

        println!("login finished.");
        let refresh_token = AuthClient::decrypt_token(login_finish_res, &session_key)?;

        println!("writing refresh token to ./.ordinary/clients...");
        std::fs::create_dir_all(format!("./.ordinary/clients/{}", domain))?;
        std::fs::write(
            format!("./.ordinary/clients/{}/refresh_token", domain),
            refresh_token,
        )?;

        println!("logged in.");

        Ok(())
    }

    /// get access token for deployment server
    async fn get_access(domain: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        println!("checking for access token...");

        let access_token = std::fs::read(format!("./.ordinary/clients/{}/access_token", domain));

        if if let Ok(access_token) = &access_token {
            if access_token.len() < 4 {
                println!("access token doesn't have expiration; fetching...");
                true
            } else {
                if check_exp(&access_token)? == false {
                    println!("access token expired; refetching...");
                    true
                } else {
                    false
                }
            }
        } else {
            println!("access token not present; fetching...");
            true
        } {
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

            println!("writing access token to ./.ordinary/clients...");
            std::fs::write(
                format!("./.ordinary/clients/{}/access_token", domain),
                &access_token,
            )?;

            println!("access granted.");
            Ok(access_token.to_vec())
        } else {
            println!("access granted.");
            let token = access_token?;
            Ok(token)
        }
    }

    /// build project locally
    pub async fn build(proj_path: &str) -> Result<(), Box<dyn std::error::Error>> {
        println!("building whole project...");
        hammertime::build(proj_path)?;

        Ok(())
    }

    /// deploy app to a deployment server
    pub async fn deploy(domain: &str, proj_path: &str) -> Result<u16, Box<dyn std::error::Error>> {
        println!("starting 'deploy'...");

        let client = reqwest::Client::new();

        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let access_token = Self::get_access(domain).await?;

        println!("deploying app...");
        let deploy_res = client
            .put(format!("{domain}/app_deploy"))
            .body(config_json)
            .header("authorization", b64.encode(access_token))
            .send()
            .await?
            .bytes()
            .await?;

        if deploy_res.len() == 2 {
            let port = u16::from_be_bytes([deploy_res[0], deploy_res[1]]);

            println!("app deployed; running on port :{}.", port);
            Ok(port)
        } else {
            Err("response is not a port number".into())
        }
    }

    /// write a single asset
    pub async fn write(
        domain: &str,
        proj_path: &str,
        asset_path: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        if let Some(assets) = config.assets {
            println!("starting 'write'...");

            let path = Path::new(proj_path).join(assets.dir_path).join(asset_path);

            let content = std::fs::read(path)?;

            let access_token = Self::get_access(domain).await?;
            let client = reqwest::Client::new();

            println!("writing {} to {}...", asset_path, config.domain);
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

            println!("write complete.")
        }

        Ok(())
    }

    /// write all assets in assets dir_path
    pub async fn write_all(
        domain: &str,
        proj_path: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        let paths: Arc<Mutex<Vec<(String, PathBuf)>>> = Arc::new(Mutex::new(vec![]));

        if let Some(assets) = config.assets {
            println!("starting 'write_all'...");

            println!("gathering asset paths from {}...", assets.dir_path);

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

            let access_token = Self::get_access(domain).await?;

            let client = reqwest::Client::new();

            let paths = Arc::clone(&paths);
            let paths = paths.lock().unwrap().clone();

            for (path, file_path) in paths {
                let content = std::fs::read(file_path)?;

                println!("writing {} to {}...", path, config.domain);
                client
                    .put(format!("{domain}/assets_write/{}/{}", config.domain, path))
                    .body(content)
                    .header("authorization", b64.encode(&access_token))
                    .send()
                    .await?
                    .bytes()
                    .await?;

                println!("all assets written.");
            }
        }

        Ok(())
    }

    async fn write_frontend_assets(
        domain: &str,
        proj_path: &str,
        app_domain: &str,
        access_token: &Vec<u8>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        println!("starting 'write_frontend_assets'...");
        let core_js = std::fs::read(Path::new(proj_path).join(".ordinary/gen/client/js/core.js"))?;
        let js_client_js =
            std::fs::read(Path::new(proj_path).join(".ordinary/gen/client/js/client.js"))?;
        let client_js =
            std::fs::read(Path::new(proj_path).join(".ordinary/gen/client/wasm/client.js"))?;
        let client_wasm =
            std::fs::read(Path::new(proj_path).join(".ordinary/gen/client/wasm/client_bg.wasm"))?;

        let client = reqwest::Client::new();

        println!("writing js/core.js to assets...");
        client
            .put(format!("{domain}/assets_write/{}/js/core.js", app_domain))
            .body(core_js)
            .header("authorization", b64.encode(access_token))
            .send()
            .await?
            .bytes()
            .await?;
        println!("js/core.js written to assets.");

        println!("writing js/client.js to assets...");
        client
            .put(format!("{domain}/assets_write/{}/js/client.js", app_domain))
            .body(js_client_js)
            .header("authorization", b64.encode(access_token))
            .send()
            .await?
            .bytes()
            .await?;
        println!("js/client.js written to assets.");

        println!("writing wasm/client.js to assets...");
        client
            .put(format!(
                "{domain}/assets_write/{}/wasm/client.js",
                app_domain
            ))
            .body(client_js)
            .header("authorization", b64.encode(access_token))
            .send()
            .await?
            .bytes()
            .await?;
        println!("wasm/client.js written to assets.");

        println!("writing wasm/client_bg.wasm to assets...");
        client
            .put(format!(
                "{domain}/assets_write/{}/wasm/client_bg.wasm",
                app_domain
            ))
            .body(client_wasm)
            .header("authorization", b64.encode(access_token))
            .send()
            .await?
            .bytes()
            .await?;
        println!("wasm/client_bg.wasm written to assets.");

        Ok(())
    }

    /// upload a single template
    pub async fn upload(
        domain: &str,
        proj_path: &str,
        template_name: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        if let Some(templates) = config.templates {
            println!("starting 'upload'...");

            let access_token = Self::get_access(domain).await?;

            Self::write_frontend_assets(domain, proj_path, &config.domain, &access_token).await?;

            let client = reqwest::Client::new();

            for template in templates {
                if template.name == template_name {
                    let bin_path = Path::new(proj_path)
                        .join(".ordinary/gen/server")
                        .join(&template.name)
                        .join("target/wasm32-wasip1/release/template.wasm");

                    let template_bytes = std::fs::read(bin_path)?;

                    println!(
                        "uploading template '{}' to {} with idx {}...",
                        template.name, config.domain, template.idx
                    );
                    client
                        .put(format!(
                            "{domain}/template_upload/{}/{}",
                            config.domain, template.idx
                        ))
                        .body(template_bytes)
                        .header("authorization", b64.encode(&access_token))
                        .send()
                        .await?
                        .bytes()
                        .await?;
                    println!("successfully uploaded template '{}'.", template.name);
                }
            }
        }

        Ok(())
    }

    /// upload all templates
    pub async fn upload_all(
        domain: &str,
        proj_path: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        if let Some(templates) = config.templates {
            println!("starting 'upload_all'...");

            let access_token = Self::get_access(domain).await?;

            Self::write_frontend_assets(domain, proj_path, &config.domain, &access_token).await?;

            let client = reqwest::Client::new();

            for template in templates {
                let bin_path = Path::new(proj_path)
                    .join(".ordinary/gen/server")
                    .join(&template.name)
                    .join("target/wasm32-wasip1/release/template.wasm");

                let template_bytes = std::fs::read(bin_path)?;

                println!(
                    "uploading template '{}' to {} with idx {}...",
                    template.name, config.domain, template.idx
                );
                client
                    .put(format!(
                        "{domain}/template_upload/{}/{}",
                        config.domain, template.idx
                    ))
                    .body(template_bytes)
                    .header("authorization", b64.encode(&access_token))
                    .send()
                    .await?
                    .bytes()
                    .await?;
            }

            println!("all templates successfully uploaded.");
        }

        Ok(())
    }

    /// install single action
    pub async fn install(
        domain: &str,
        proj_path: &str,
        action_name: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        if let Some(actions) = config.actions {
            println!("starting 'install'...");

            let access_token = Self::get_access(domain).await?;

            Self::write_frontend_assets(domain, proj_path, &config.domain, &access_token).await?;

            let client = reqwest::Client::new();

            for action in actions {
                if action.name == action_name {
                    let bin_path = Path::new(proj_path)
                        .join(&action.dir_path)
                        .join("target/wasm32-wasip1/release/action.wasm");

                    println!("{:?}, {}", bin_path, bin_path.exists());

                    let action_bytes = std::fs::read(bin_path)?;

                    println!(
                        "installing action '{}' to {} with idx {}...",
                        action.name, config.domain, action.idx
                    );

                    client
                        .put(format!(
                            "{domain}/action_install/{}/{}",
                            config.domain, action.idx
                        ))
                        .body(action_bytes)
                        .header("authorization", b64.encode(&access_token))
                        .send()
                        .await?
                        .bytes()
                        .await?;

                    println!("successfully installed action '{}'.", action.name);
                }
            }
        }

        Ok(())
    }

    /// install all actions
    pub async fn install_all(
        domain: &str,
        proj_path: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        if let Some(actions) = config.actions {
            println!("starting 'install_all'...");

            let access_token = Self::get_access(domain).await?;

            Self::write_frontend_assets(domain, proj_path, &config.domain, &access_token).await?;

            let client = reqwest::Client::new();

            for action in actions {
                let bin_path = Path::new(proj_path)
                    .join(&action.dir_path)
                    .join("target/wasm32-wasip1/release/action.wasm");

                let action_bytes = std::fs::read(bin_path)?;

                println!(
                    "installing action '{}' to {} with idx {}...",
                    action.name, config.domain, action.idx
                );
                client
                    .put(format!(
                        "{domain}/action_install/{}/{}",
                        config.domain, action.idx
                    ))
                    .body(action_bytes)
                    .header("authorization", b64.encode(&access_token))
                    .send()
                    .await?
                    .bytes()
                    .await?;
            }

            println!("all actions successfully installed.");
        }

        Ok(())
    }

    pub async fn update(domain: &str, proj_path: &str) -> Result<(), Box<dyn std::error::Error>> {
        println!("starting 'update'...");

        let path = Path::new(proj_path).join("ordinary.json");
        let config_json = read_to_string(path)?;

        let config: AppConfig = serde_json::from_str(&config_json)?;

        if let Some(content) = config.content {
            let content_path = Path::new(proj_path).join(content.file_path);
            let content_json = read_to_string(content_path)?;

            // todo: do validations down here too, to limit the work the server has to do

            let access_token = Self::get_access(domain).await?;
            let client = reqwest::Client::new();

            println!("updating content on deployment server...");
            client
                .put(format!("{domain}/content_update/{}", config.domain))
                .body(content_json)
                .header("authorization", b64.encode(&access_token))
                .send()
                .await?
                .bytes()
                .await?;
        }

        println!("content updated.");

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
