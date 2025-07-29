use std::error::Error;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::process::Command;

// ?? will need to have real cert management likely using https://crates.io/crates/instant-acme

/// writes crt.pem and key.pem to directory
pub fn generate_self_signed_localhost_certs(
    cert_dir_path: impl AsRef<Path>,
) -> Result<(), Box<dyn Error>> {
    let cert_path = cert_dir_path.as_ref().join("crt.pem");
    let key_path = cert_dir_path.as_ref().join("key.pem");

    if cert_path.exists() && key_path.exists() {
        tracing::debug!("localhost open ssl certs already generated!");
        return Ok(());
    }

    std::fs::create_dir_all(&cert_dir_path)?;
    let curr_dir = std::env::current_dir()?;
    std::env::set_current_dir(&cert_dir_path)?;

    let mut config_file = File::create("config")?;

    config_file.write_all(
        b"[dn]
    CN=localhost
    [req]
    distinguished_name = dn
    [EXT]
    subjectAltName=DNS:localhost
    keyUsage=digitalSignature
    extendedKeyUsage=serverAuth",
    )?;

    tracing::debug!("running openssl...");

    let output = Command::new("openssl")
        .args([
            "req",
            "-x509",
            "-out",
            "crt.pem",
            "-keyout",
            "key.pem",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-sha256",
            "-subj",
            "/CN=localhost",
            "-extensions",
            "EXT",
            "-config",
            "./config",
        ])
        .output()?;

    if !output.status.success() {
        tracing::error!(
            "failed to generate openssl certs for preview on localhost: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    } else {
        tracing::info!("localhost open ssl certs successfully generated!")
    }

    std::env::set_current_dir(curr_dir)?;

    Ok(())
}
