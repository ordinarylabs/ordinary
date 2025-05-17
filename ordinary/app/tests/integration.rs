use std::net::SocketAddr;

use tokio::net::TcpListener;

use cbwaw::AuthClient;

use configinator::{AccessToken, AppConfig, AuthConfig, RefreshToken};
use skyhook::{self, App};

async fn server() -> Result<SocketAddr, Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("0.0.0.0:0").await.unwrap();
    let addr = listener.local_addr()?;

    let app = App::new(AppConfig {
        domain: "test.example.com".into(),
        auth: AuthConfig {
            refresh_token: RefreshToken {
                lifetime: 60 * 60 * 24,
            },
            access_token: AccessToken {
                lifetime: 60 * 60 * 24,
                definition: notatype::Kind::Bool,
            },
        },
        globals: None,
        models: None,
        integrations: None,
        actions: None,
        assets: None,
        templates: None,
        content: None,
        flags: None,
    })?;

    tokio::spawn(async move {
        app.start(listener).await.unwrap();
    });

    Ok(addr)
}

#[tokio::test]
async fn all() -> Result<(), Box<dyn std::error::Error>> {
    let addr = server().await?;
    let client = reqwest::Client::new();

    // register

    let (state, reg_start_req) = AuthClient::registration_start_req(b"username", b"password")?;

    let reg_start_res = client
        .put(format!("http://{addr}/registration_start"))
        .body(reg_start_req)
        .send()
        .await?
        .bytes()
        .await?;

    let (private_key, reg_finish_req) =
        AuthClient::registration_finish_req(b"username", b"password", &state, &reg_start_res)?;

    let reg_finish_res = client
        .put(format!("http://{addr}/registration_finish"))
        .body(reg_finish_req)
        .send()
        .await?
        .bytes()
        .await?;

    let mfa_code = AuthClient::decrypt_totp_mfa_code(
        reg_finish_res,
        private_key,
        "test".into(),
        "username".into(),
    )?;

    // login

    let (state, login_start_req) = AuthClient::login_start_req(b"username", b"password")?;
    let login_start_res = client
        .put(format!("http://{addr}/login_start"))
        .body(login_start_req)
        .send()
        .await?
        .bytes()
        .await?;

    let (login_finish_req, session_key) =
        AuthClient::login_finish_req(b"username", b"password", mfa_code, &state, &login_start_res)?;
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
