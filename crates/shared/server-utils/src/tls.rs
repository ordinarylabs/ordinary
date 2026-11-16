// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::{build_acme_tls, rustls_server_config_from_bytes, rustls_server_config_from_paths};
use anyhow::bail;
use ordinary_config::{TlsAlpn, TlsConfig, TlsSource};
use ordinary_storage::OrdinaryStorage;
use rustls_acme::AcmeState;
use rustls_acme::rustls::ServerConfig;
use std::path::{Path, PathBuf};
use std::sync::Arc;

type TlsComponents = (
    Arc<ServerConfig>,
    Option<Arc<ServerConfig>>,
    Option<(AcmeState<std::io::Error>, Vec<String>)>,
);

/// `(server_tls, acme_tls, acme_state)`
pub fn get_tls_components(
    storage: Option<&OrdinaryStorage>,
    cert_dir_path: impl AsRef<Path>,
    domains: &[String],
    tls_config: &TlsConfig,
    contacts: Vec<String>,
) -> anyhow::Result<TlsComponents> {
    let protocols = tls_config.protocols();

    let (server_config, acme_config, acme_state) = match &tls_config.source {
        TlsSource::Acme { directory, .. } => {
            let (acme_state, acme_config, server_config) = build_acme_tls(
                cert_dir_path,
                &directory.to_url(),
                domains,
                contacts,
                &protocols,
            )?;

            (
                server_config,
                Some(acme_config),
                Some((acme_state, domains.to_vec())),
            )
        }
        TlsSource::Secrets {
            key_name,
            cert_name,
        } => {
            let server_config = get_local_certs(
                storage,
                &cert_dir_path,
                Some((key_name.clone(), cert_name.clone())),
                None,
                &protocols,
            )?;

            (server_config, None, None)
        }
        TlsSource::FileSystem {
            cert_path,
            key_path,
        } => {
            let server_config = get_local_certs(
                None,
                &cert_dir_path,
                None,
                Some((
                    Path::new(key_path).to_path_buf(),
                    Path::new(cert_path).to_path_buf(),
                )),
                &protocols,
            )?;

            (server_config, None, None)
        }
        TlsSource::SelfSigned => {
            let server_config = get_local_certs(None, &cert_dir_path, None, None, &protocols)?;

            (server_config, None, None)
        }
    };

    Ok((server_config, acme_config, acme_state))
}

fn get_local_certs<P>(
    storage: Option<&OrdinaryStorage>,
    cert_dir_path: &P,
    secret_names: Option<(String, String)>,
    cert_paths: Option<(PathBuf, PathBuf)>,
    alpn_protocols: &[TlsAlpn],
) -> anyhow::Result<Arc<ServerConfig>>
where
    P: AsRef<Path>,
{
    Ok(if let Some((key_name, cert_name)) = secret_names {
        let Some(storage) = storage else {
            bail!("no storage for secrets based TLS");
        };

        let Some(key_secret) = storage.secrets.get(&key_name)? else {
            bail!("key_secret not found");
        };
        let Some(cert_secret) = storage.secrets.get(&cert_name)? else {
            bail!("cert_secret not found");
        };

        rustls_server_config_from_bytes(key_secret.as_ref(), cert_secret.as_ref(), alpn_protocols)?
    } else if let Some((key_path, cert_path)) = cert_paths {
        rustls_server_config_from_paths(key_path, cert_path, alpn_protocols)?
    } else {
        let cert_dir_path = cert_dir_path.as_ref();

        crate::generate_self_signed_loopback_certs(cert_dir_path)?;

        rustls_server_config_from_paths(
            cert_dir_path.join("key.pem"),
            cert_dir_path.join("crt.pem"),
            alpn_protocols,
        )?
    })
}
