use std::net::SocketAddr;

use tokio::net::TcpListener;

use cbwaw::{AuthClient, DefaultCipherSuite, OsRng, ServerSetup};

use configinator::AppConfig;
use skyhook::{self, App};

async fn server() -> Result<SocketAddr, Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("0.0.0.0:0").await.unwrap();
    let addr = listener.local_addr()?;

    let mut rng = OsRng;
    let opaque = ServerSetup::<DefaultCipherSuite>::new(&mut rng);
    let serialized_opaque = opaque.serialize();

    let signing_key = ed25519_dalek::SigningKey::generate(&mut rng);
    let verifying_key = signing_key.verifying_key();

    let app = App::new(
        AppConfig {
            domain: "test.example.com".into(),
            auth: None,
            globals: None,
            models: None,
            integrations: None,
            actions: None,
            assets: None,
            templates: None,
            content: None,
            flags: None,
        },
        &serialized_opaque[..],
        [0u8; 32],
        signing_key.to_bytes(),
        verifying_key.to_bytes(),
        [0u8; 32],
    )?;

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
