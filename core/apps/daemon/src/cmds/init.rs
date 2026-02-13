// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use ordinary_api::server::OrdinaryApiServer;
use qrcodegen::{QrCode, QrCodeEcc};
use std::error::Error;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

pub fn run(
    environment: &str,
    api_domain: &str,
    password: &str,
    data_dir: &str,
    storage_size: usize,
    mfa_stored: bool,
) -> Result<(), Box<dyn Error>> {
    tracing::debug!("initializing API server...");

    let environment_path = Path::new(&data_dir).join("environments").join(environment);

    match OrdinaryApiServer::init(
        environment,
        api_domain,
        password,
        Path::new(data_dir),
        storage_size,
        Arc::new(None),
    ) {
        Ok((mfa_url, secret)) => {
            if mfa_stored {
                let mut mfa_secret_file = File::create(environment_path.join("mfa_secret"))?;
                mfa_secret_file.write_all(&secret)?;
            } else {
                // taken from QR code demo on qrcodegen repo https://github.com/nayuki/QR-Code-generator/blob/2c9044de6b049ca25cb3cd1649ed7e27aa055138/rust/examples/qrcodegen-demo.rs#L196
                let qr: QrCode = QrCode::encode_text(&mfa_url, QrCodeEcc::Medium)?;
                let border: i32 = 4;
                for y in -border..qr.size() + border {
                    for x in -border..qr.size() + border {
                        let c: char = if qr.get_module(x, y) { '█' } else { ' ' };
                        print!("{c}{c}");
                    }
                    println!();
                }
                println!("{mfa_url}");
            }
        }
        Err(err) => tracing::error!(err),
    }

    Ok(())
}
