use rcgen::{CertifiedKey, generate_simple_self_signed};
use std::error::Error;
use std::fs::File;
use std::io::Write;
use std::path::Path;

// ?? will need to have real cert management likely using https://crates.io/crates/instant-acme

/// writes crt.pem and key.pem to directory
pub fn generate_self_signed_localhost_certs(
    cert_dir_path: impl AsRef<Path>,
) -> Result<(), Box<dyn Error>> {
    let cert_path = cert_dir_path.as_ref().join("crt.pem");
    let key_path = cert_dir_path.as_ref().join("key.pem");

    if cert_path.exists() && key_path.exists() {
        tracing::debug!("localhost cert already generated!");
        return Ok(());
    }

    std::fs::create_dir_all(&cert_dir_path)?;

    let subject_alt_names = vec!["localhost".to_string()];

    let CertifiedKey { cert, signing_key } = match generate_simple_self_signed(subject_alt_names) {
        Ok(ck) => {
            tracing::info!("successfully generated localhost cert!");
            ck
        }
        Err(err) => {
            tracing::error!("failed to create localhost cert.");
            return Err(err.into());
        }
    };

    let mut cert_file = File::create(cert_path)?;
    let mut key_file = File::create(key_path)?;

    cert_file.write_all(cert.pem().as_bytes())?;
    key_file.write_all(signing_key.serialize_pem().as_bytes())?;

    Ok(())
}
