// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use std::{error::Error, net::SocketAddr, path::Path, sync::Arc};

use ordinary_api::{client::OrdinaryApiClient, server::OrdinaryApiServer};
use ordinary_utils::shutdown_signal;
use tokio::net::TcpListener;
use totp_rs::{Secret, TOTP};

static USER_AGENT: &str = concat!(env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION"));

async fn server() -> anyhow::Result<(SocketAddr, Vec<u8>)> {
    if tokio_rustls::rustls::crypto::ring::default_provider()
        .install_default()
        .is_err()
    {
        tracing::error!("failed to get rustls default provider");
    }

    let listener = TcpListener::bind("0.0.0.0:0").await?;
    let addr = listener.local_addr()?;

    // !! environment clean

    let environment_dir = Path::new(".ordinary").join("environments").join("test");

    if std::fs::read_dir(&environment_dir).is_ok() {
        std::fs::remove_dir_all(&environment_dir)?;
    }

    std::fs::create_dir_all(&environment_dir)?;

    let storage_size = 16384 * 64 * 10;

    let server_span = tracing::info_span!("test");

    let (_, mfa_secret) = OrdinaryApiServer::init(
        "test",
        "api.example.com",
        "root_password",
        ".ordinary",
        storage_size,
        Arc::new(None),
    )?;

    let api_server = OrdinaryApiServer::new(
        "test",
        "api.example.com",
        ".ordinary",
        storage_size,
        Arc::new(None),
    )?;

    tokio::spawn(async move {
        api_server
            .start::<&str, _>(
                server_span,
                ordinary_api::server::SecurityMode::Insecure,
                listener,
                false,
                false,
                false,
                false,
                "api.example.com".into(),
                &["example@api.example.com".into()],
                &None,
                &["example.com".into()],
                None,
                false,
                false,
                None,
                false,
                shutdown_signal,
            )
            .await
            .expect("server crashed");
    });

    Ok((addr, mfa_secret))
}

#[tokio::test]
async fn admin() -> Result<(), Box<dyn Error>> {
    let (addr, mfa_secret) = server().await?;

    let addr = format!("http://{addr}");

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

    // !! client clean

    let client_dir = Path::new(".ordinary")
        .join("clients")
        .join("api.example.com");

    if std::fs::read_dir(&client_dir).is_ok() {
        std::fs::remove_dir_all(&client_dir)?;
    }

    std::fs::create_dir_all(&client_dir)?;

    // !! `api.example.com` API root login

    let root_client =
        OrdinaryApiClient::new(&addr, "root", Some("api.example.com"), false, USER_AGENT)?;

    root_client.login("root_password", &mfa_code).await?;

    // !! `example.com` API account invite

    let invite_token = root_client
        .invite_api_account("my.example.com", "admin", vec![0])
        .await?;

    // `example.com` API registration

    let api_client =
        OrdinaryApiClient::new(&addr, "admin", Some("api.example.com"), false, USER_AGENT)?;

    let (totp, _recovery_codes_str) = api_client.register("api_password", &invite_token).await?;

    // `example.com` API login

    let mfa_code = totp.generate_current()?;

    api_client.login("api_password", &mfa_code).await?;

    // !! deploy

    let project_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("project");
    let project = project_path.to_str().expect("project path not a string");

    api_client.deploy(project).await?;

    // !! reset password

    api_client
        .reset_password("api_password", &mfa_code, "api_password1")
        .await?;

    // !! log in with new password

    api_client.login("api_password1", &mfa_code).await?;

    // !! store a secret

    api_client
        .store(project, "TEST_SECRET", &[1, 2, 3, 4])
        .await?;

    // todo: more tests

    Ok(())
}
