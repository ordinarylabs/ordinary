use std::{error::Error, net::SocketAddr, path::Path, sync::Arc};

use godfather::{client::AdminClient, server::Admin};
use insightful::Manager;
use tokio::net::TcpListener;
use totp_rs::{Secret, TOTP};

async fn server() -> Result<(SocketAddr, Vec<u8>), Box<dyn Error>> {
    let listener = TcpListener::bind("0.0.0.0:0").await.unwrap();
    let addr = listener.local_addr()?;

    let environment_dir = Path::new(".ordinary").join("environments").join("test");

    if std::fs::read_dir(&environment_dir).is_ok() {
        std::fs::remove_dir_all(&environment_dir)?;
    }

    std::fs::create_dir_all(&environment_dir)?;

    let log_manager = Arc::new(Manager::new(
        environment_dir.join("logs"),
        15,
        7,
        10_000,
        30,
    ));

    let (_, mfa_secret) = Admin::init(
        "test",
        "example.com",
        "password",
        ".ordinary",
        log_manager.clone(),
    )?;

    let admin = Admin::new("test", "example.com", ".ordinary", log_manager)?;

    tokio::spawn(async move {
        admin
            .start::<&str>(
                godfather::server::SecurityMode::Insecure,
                listener,
                false,
                false,
                false,
                false,
                "example.com".into(),
                vec!["example@example.com".into()],
                None,
                false,
                false,
            )
            .await
            .unwrap();
    });

    Ok((addr, mfa_secret))
}

#[tokio::test]
async fn integration() -> Result<(), Box<dyn Error>> {
    let (addr, mfa_secret) = server().await?;

    let totp = TOTP::new(
        totp_rs::Algorithm::SHA1,
        6,
        1,
        30,
        Secret::Raw(mfa_secret).to_bytes()?,
        Some("test".into()),
        "root".into(),
    )?;

    let mfa_code = totp.generate_current()?;

    AdminClient::login(
        &format!("http://{addr}"),
        "root",
        "password",
        &mfa_code,
        false,
        Some("example.com"),
    )
    .await?;

    Ok(())
}
