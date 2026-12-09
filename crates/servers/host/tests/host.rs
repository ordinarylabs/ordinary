// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use ordinary_config::OrdinaryHostConfig;
use ordinary_host::{client::OrdinaryHostClient, server::OrdinaryHostServer};
use ordinary_server_utils::{NODE_ID, ORDINARYD_SEMVER, SecurityMode, shutdown_signal};
use ordinary_test_utils::init_tracing_subscriber;
use saferlmdb::EnvBuilder;
use std::sync::Arc;
use std::{net::SocketAddr, path::Path};
use tokio::net::TcpListener;

static USER_AGENT: &str = concat!(env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION"));

async fn server() -> anyhow::Result<(SocketAddr, Vec<u8>)> {
    if tokio_rustls::rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .is_err()
    {
        tracing::error!("failed to get rustls default provider");
    }

    let listener = TcpListener::bind("0.0.0.0:0").await?;
    let addr = listener.local_addr()?;

    // !! host clean

    let data_dir = Path::new(".ordinary");

    if data_dir.exists() {
        std::fs::remove_dir_all(data_dir)?;
    }

    std::fs::create_dir_all(data_dir)?;

    let storage_size = 16384 * 64 * 10;

    let server_span = tracing::info_span!("ordinaryd", version = %*ORDINARYD_SEMVER, node = %*NODE_ID, pid = std::process::id());

    let (_, mfa_secret) = OrdinaryHostServer::init(
        "testhost.example.com",
        "root_password",
        &data_dir,
        storage_size,
        &["example@testhost.example.com".into()],
        &["example.com".into()],
        &None,
        None,
        false,
    )
    .await?;

    let config =
        OrdinaryHostConfig::get(data_dir.join("hosts").join("testhost.example.com"), true)?;
    config.validate()?;
    let host_server = OrdinaryHostServer::new(
        config,
        &data_dir,
        storage_size,
        None,
        false,
        Some(server_span.clone()),
    )
    .await?;

    tokio::spawn(async move {
        host_server
            .start::<_>(
                server_span,
                SecurityMode::Insecure,
                listener,
                false,
                true,
                true,
                true,
                None,
                true,
                false,
                None,
                false,
                false,
                shutdown_signal,
                true,
                0,
                addr.port(),
            )
            .await
            .expect("server crashed");
    });

    Ok((addr, mfa_secret))
}

#[tokio::test]
async fn admin() -> anyhow::Result<()> {
    init_tracing_subscriber("host");

    let project_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("project");
    let project = project_path.to_str().expect("project path not a string");

    ordinary_build::app(project, true)?;

    let (addr, mfa_secret) = server().await?;

    let addr = format!("http://{addr}");

    let totp = totp_rs::Builder::new()
        .with_algorithm(totp_rs::Algorithm::SHA1)
        .with_secret(mfa_secret.as_slice())
        .with_issuer(Some("test"))
        .with_account_name("root")
        .build()?;

    let mfa_code = totp.generate_current().to_string();

    // !! client clean

    let client_dir = Path::new(".ordinary")
        .join("clients")
        .join("testhost.example.com");

    if std::fs::read_dir(&client_dir).is_ok() {
        std::fs::remove_dir_all(&client_dir)?;
    }

    std::fs::create_dir_all(&client_dir)?;

    let storage_size = 16384 * 64 * 10;
    let ps = page_size::get() as u64;

    let remainder = storage_size % ps;
    let mapsize = (storage_size - remainder) + ps;

    tracing::debug!(mapsize = %bytesize::ByteSize(mapsize).display().si_short());

    let data_path = Path::new(".ordinary").join("cli").join("data");

    if data_path.exists() {
        std::fs::remove_dir_all(&data_path)?;
    }

    std::fs::create_dir_all(&data_path)?;

    let env = Arc::new(unsafe {
        let mut env_builder = EnvBuilder::new()?;
        env_builder.set_maxreaders(126)?;
        env_builder.set_mapsize(usize::try_from(mapsize)?)?;
        env_builder.set_maxdbs(14)?;
        env_builder.open(
            data_path.to_str().expect("store_path not a str"),
            // todo: flags should be configurable
            // &(saferlmdb::open::Flags::NORDAHEAD
            //                | saferlmdb::open::Flags::WRITEMAP
            //                | saferlmdb::open::Flags::MAPASYNC),
            &saferlmdb::open::Flags::NORDAHEAD,
            0o600,
        )?
    });

    scopeguard::defer! {
        let entry = keyring::Entry::new("ordinary", "test").expect("failed to get keyring entry");
        entry.delete_credential().expect("failed to delete cred");
    }

    let secrets_store = OrdinaryHostClient::secrets_store("test", &env)?;

    // !! `testhost.example.com` API root login

    let root_client = OrdinaryHostClient::new(
        &addr,
        "root",
        Some("testhost.example.com"),
        false,
        USER_AGENT,
        true,
        secrets_store.clone(),
    )?;

    root_client.host_login("root_password", &mfa_code).await?;

    // !! `example.com` API account invite

    let invite_token = root_client
        .host_invite_account("test.example.com", "admin", vec![0])
        .await?;

    // `example.com` API registration

    let admin_client = OrdinaryHostClient::new(
        &addr,
        "admin",
        Some("testhost.example.com"),
        false,
        USER_AGENT,
        true,
        secrets_store,
    )?;

    scopeguard::defer! {
        root_client.clear_credentials("testhost.example.com", "root");
        admin_client.clear_credentials("testhost.example.com", "admin");

        root_client.clear_access_token("testhost.example.com", "root");
        admin_client.clear_access_token("testhost.example.com", "admin");
    }

    let (totp, recovery_codes_str) = admin_client
        .host_register("host_password", &invite_token)
        .await?;

    let mut recovery_code1 = String::new();
    let mut recovery_code2 = String::new();

    for (i, c) in recovery_codes_str.chars().enumerate() {
        if i < 11 {
            recovery_code1 = format!("{recovery_code1}{c}");
        } else if i < 22 {
            recovery_code2 = format!("{recovery_code2}{c}");
        } else {
            break;
        }
    }

    // `example.com` API login

    let mfa_code = totp.generate_current().to_string();

    admin_client.host_login("host_password", &mfa_code).await?;

    // !! deploy

    admin_client.app_deploy(project, false).await?;

    // !! deploy x2

    admin_client.app_deploy(project, false).await?;

    // !! kill

    admin_client.app_kill(project).await?;

    // !! restart

    admin_client.app_restart(project).await?;

    // !! reset password

    let mfa_code = totp.generate_current().to_string();

    admin_client
        .host_reset_password("host_password", &mfa_code, "host_password1")
        .await?;

    // !! log in with new password

    let mfa_code = totp.generate_current().to_string();

    admin_client.host_login("host_password1", &mfa_code).await?;

    // !! forgot password

    admin_client
        .host_forgot_password("host_password2", &recovery_code1)
        .await?;

    // !! log in with new password

    let mfa_code = totp.generate_current().to_string();

    admin_client.host_login("host_password2", &mfa_code).await?;

    // !! MFA TOTP reset

    let mfa_code = totp.generate_current().to_string();

    let totp = admin_client
        .host_mfa_totp_reset("host_password2", &mfa_code)
        .await?;

    // !! log in with new MFA TOTP

    let mfa_code = totp.generate_current().to_string();

    admin_client.host_login("host_password2", &mfa_code).await?;

    // !! MFA TOTP lost

    let totp = admin_client
        .host_mfa_totp_lost("host_password2", &recovery_code2)
        .await?;

    // !! log in with new MFA TOTP

    let mfa_code = totp.generate_current().to_string();

    admin_client.host_login("host_password2", &mfa_code).await?;

    // !! recovery codes reset

    let mfa_code = totp.generate_current().to_string();

    let recovery_codes_str = admin_client
        .host_recovery_codes_reset("host_password2", &mfa_code)
        .await?;

    let mut recovery_code3 = String::new();

    for (i, c) in recovery_codes_str.chars().enumerate() {
        if i < 11 {
            recovery_code3 = format!("{recovery_code3}{c}");
        } else {
            break;
        }
    }

    // !! forgot password

    admin_client
        .host_forgot_password("host_password3", &recovery_code3)
        .await?;

    // !! log in with new password

    let mfa_code = totp.generate_current().to_string();

    admin_client.host_login("host_password3", &mfa_code).await?;

    // !! store a secret

    admin_client
        .app_secrets_store(project, "TEST_SECRET", &[1, 2, 3, 4])
        .await?;

    // !! restart

    let _ports = admin_client
        .app_restart(project)
        .await?
        .ports
        .unwrap_or_default();

    // todo: more tests

    Ok(())
}
