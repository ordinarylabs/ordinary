use std::{net::SocketAddr, sync::Arc};

use sha2::{Digest, Sha256};
use stewball::saferlmdb::{self, EnvBuilder};
use tokio::net::TcpListener;

use cbwaw::{Auth, AuthClient};

use configinator::{AdminCapabilities, AppConfig};
use skyhook::{self, server::App};

async fn server() -> Result<SocketAddr, Box<dyn std::error::Error>> {
    let config = AppConfig {
        domain: "example.com".into(),
        version: "0.1.0".into(),
        contacts: vec![],
        port: Some(8080),
        redirect_port: None,
        logging: None,
        error: None,
        auth: None,
        globals: None,
        secrets: None,
        models: None,
        integrations: None,
        actions: None,
        assets: None,
        templates: None,
        content: None,
        flags: None,
    };

    let capabilities = AdminCapabilities {
        accounts: true,
        templates: true,
        actions: true,
        integrations: true,
        secrets: true,
    };

    let listener = TcpListener::bind("0.0.0.0:0").await.unwrap();
    let addr = listener.local_addr()?;

    let store_path = format!("./.ordinary/{}/store", config.domain);

    std::fs::create_dir_all(&store_path)?;

    let env = Arc::new(unsafe {
        let mut env_builder = EnvBuilder::new().unwrap();
        env_builder.set_maxreaders(126).unwrap();
        env_builder.set_mapsize(16384 * 2560).unwrap();
        env_builder.set_maxdbs(13).unwrap();
        env_builder
            .open(&store_path, saferlmdb::open::Flags::empty(), 0o600)
            .unwrap()
    });

    let auth = Arc::new(Auth::new(
        config.domain.clone(),
        config.auth.clone(),
        [0u8; 32],
        env.clone(),
    )?);

    let storage = Arc::new(stewball::Storage::new(
        if let Some(models) = &config.models {
            models.clone()
        } else {
            vec![]
        },
        if let Some(content) = &config.content {
            content.definitions.clone()
        } else {
            vec![]
        },
        [0u8; 32],
        env.clone(),
        std::path::Path::new(&store_path).join("search"),
        false,
    )?);

    let app = App::new(
        config,
        capabilities,
        auth,
        storage,
        false,
        false,
        false,
        None,
    )?;

    tokio::spawn(async move {
        app.start::<&str>(
            listener,
            None,
            skyhook::server::SecurityMode::Insecure,
            None,
        )
        .await
        .unwrap();
    });

    Ok(addr)
}

#[tokio::test]
async fn all() -> Result<(), Box<dyn std::error::Error>> {
    let addr = server().await?;
    let client = reqwest::Client::new();

    // register

    let (state, reg_start_req) = AuthClient::registration_start_req(b"account", b"password", None)?;

    let reg_start_res = client
        .put(format!("http://{addr}/registration_start"))
        .body(reg_start_req)
        .send()
        .await?
        .bytes()
        .await?;

    let (private_key, reg_finish_req) =
        AuthClient::registration_finish_req(b"account", b"password", &state, &reg_start_res)?;

    let reg_finish_res = client
        .put(format!("http://{addr}/registration_finish"))
        .body(reg_finish_req)
        .send()
        .await?
        .bytes()
        .await?;

    let (mfa_code, _) = AuthClient::decrypt_totp_mfa_code(
        reg_finish_res,
        private_key,
        "test".into(),
        "account".into(),
    )?;

    // login

    let (state, login_start_req) = AuthClient::login_start_req(b"account", b"password")?;
    let login_start_res = client
        .put(format!("http://{addr}/login_start"))
        .body(login_start_req)
        .send()
        .await?
        .bytes()
        .await?;

    let mut mfa_input = b"example.com".to_vec();
    mfa_input.extend_from_slice(b"account");
    mfa_input.extend_from_slice(mfa_code.as_bytes());

    let mut hasher = Sha256::new();
    hasher.update(&mfa_input);
    let mfa_hash = hasher.finalize().to_vec();

    let (login_finish_req, session_key) = AuthClient::login_finish_req(
        b"account",
        b"password",
        &mfa_hash,
        &state,
        &login_start_res,
        None,
    )?;
    let login_finish_res = client
        .put(format!("http://{addr}/login_finish"))
        .body(login_finish_req)
        .send()
        .await?
        .bytes()
        .await?;

    let refresh_token = AuthClient::decrypt_token(login_finish_res, &session_key)?;

    assert_eq!(refresh_token.len(), 48);

    // todo

    Ok(())
}
