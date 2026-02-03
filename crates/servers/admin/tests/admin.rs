use std::{error::Error, net::SocketAddr, path::Path, sync::Arc};

use godfather::{client::AdminClient, server::Admin};
use ordinary_monitor::Manager;
use ordinary_utils::shutdown_signal;
use tokio::net::TcpListener;
use totp_rs::{Secret, TOTP};

async fn server() -> Result<(SocketAddr, Vec<u8>), Box<dyn Error>> {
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

    let log_manager = Arc::new(Manager::new(
        environment_dir.join("logs"),
        "admin.example.com".into(),
        (15, 45),
        7,
        Some(server_span.clone()),
        true,
    )?);

    let (_, mfa_secret) = Admin::init(
        "test",
        "admin.example.com",
        "root_password",
        ".ordinary",
        storage_size,
        log_manager.clone(),
    )?;

    let admin = Admin::new(
        "test",
        "admin.example.com",
        ".ordinary",
        storage_size,
        log_manager,
    )?;

    tokio::spawn(async move {
        admin
            .start::<&str, _>(
                server_span,
                godfather::server::SecurityMode::Insecure,
                listener,
                false,
                false,
                false,
                false,
                "admin.example.com".into(),
                vec!["example@admin.example.com".into()],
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
        .join("admin.example.com");

    if std::fs::read_dir(&client_dir).is_ok() {
        std::fs::remove_dir_all(&client_dir)?;
    }

    std::fs::create_dir_all(&client_dir)?;

    // !! `admin.example.com` root login

    let root_client = AdminClient::new(&addr, "root", Some("admin.example.com"), false);

    root_client.login("root_password", &mfa_code).await?;

    // !! `example.com` admin account invite

    let invite_token = root_client
        .invite_admin_account("example.com", "admin", vec![0])
        .await?;

    // `example.com` admin registration

    let admin_client = AdminClient::new(&addr, "admin", Some("admin.example.com"), false);

    let (totp, _recovery_codes_str) = admin_client
        .register("admin_password", &invite_token)
        .await?;

    // `example.com` admin login

    let mfa_code = totp.generate_current()?;

    admin_client.login("admin_password", &mfa_code).await?;

    // !! deploy

    let project_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("project");
    let project = project_path.to_str().expect("project path not a string");

    admin_client.deploy(project).await?;

    // todo: more tests

    // !! reset password

    admin_client
        .reset_password("admin_password", &mfa_code, "admin_password1")
        .await?;

    // !! log in with new password

    admin_client.login("admin_password1", &mfa_code).await?;

    Ok(())
}
