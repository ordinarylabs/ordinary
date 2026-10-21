// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::OrdinaryAppServer;
use anyhow::bail;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::Redirect;
use hashbrown::{HashMap, HashSet};
use hyper_util::rt::TokioIo;
use ordinary_server_utils::tcp::{handle_handshake, handle_stream};
use ordinary_server_utils::{
    ProvisionMode, SecurityMode, WrappedRedactedHashingAlg, get_host_fwd, get_mapped_ip_for_addr,
    redirect_service, rustls_server_config_from_bytes, rustls_server_config_from_paths,
};
use rustls_acme::AcmeConfig;
use rustls_acme::caches::DirCache;
use rustls_acme::rustls::crypto::ring;
use rustls_acme::rustls::server::Acceptor;
use rustls_acme::rustls::{ClientConfig, ServerConfig};
use rustls_platform_verifier::BuilderVerifierExt;
use std::net::SocketAddr;
use std::path::Path;
use std::process;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::time::timeout;
use tokio_rustls::{LazyConfigAcceptor, TlsAcceptor};

#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
pub async fn start<P, F>(
    server: &OrdinaryAppServer,
    host: Option<&str>,
    listener: TcpListener,
    redirect_listener: Option<TcpListener>,
    proxy_listeners: Option<HashMap<String, TcpListener>>,
    mode: SecurityMode<P>,
    acme_config: Option<Arc<ServerConfig>>,
    server_config: Option<Arc<ServerConfig>>,
    signal: fn() -> F,
) -> anyhow::Result<()>
where
    P: AsRef<Path>,
    F: Future<Output = ()> + Send + 'static,
{
    let span = tracing::info_span!("server", pid = process::id(),);
    let span_clone = span.clone();

    let redacted_hash = if let Some(logging) = &server.config.logging
        && let Some(server) = &logging.server
        && let Some(credentials) = &server.credentials
    {
        Arc::new(Some(WrappedRedactedHashingAlg(credentials.clone())))
    } else {
        Arc::new(None)
    };

    let mut cnames = HashSet::new();

    if let Some(c) = &server.config.cnames(host) {
        for cname in c {
            cnames.insert(cname.clone());
        }
    }

    let cnames = Arc::new(cnames);
    let cnames_clone = cnames.clone();

    let domain_string = Arc::new(server.config.domain(host)?);
    let domain = domain_string.clone();

    if let Some(listener) = redirect_listener {
        let log_ips = server.log_ips;
        let log_headers = server.log_headers;

        let local_addr = listener.local_addr()?;

        let domain = domain.clone();

        tokio::spawn(async move {
            span_clone.in_scope(|| {
                tracing::info!(%domain, server = %"redirect", addr = %local_addr, provision = %"none", "listening");
            });

            let handler =
                async move |uri: Uri, headers: HeaderMap| -> anyhow::Result<Redirect, StatusCode> {
                    // todo: handle localhost redirecting
                    if let Some(host) = get_host_fwd(&headers, &uri, None)
                        && (host == *domain || cnames_clone.contains(&host))
                        && let Some(path_and_query) = uri.path_and_query()
                    {
                        return Ok(Redirect::permanent(&format!(
                            "https://{host}{}",
                            path_and_query.as_str()
                        )));
                    }

                    Err(StatusCode::NOT_FOUND)
                };

            let service = redirect_service(
                &span_clone,
                redacted_hash,
                log_ips,
                log_headers,
                handler,
                (),
                None,
            );

            if let Err(err) = axum::serve(
                listener,
                service.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(signal())
            .await
            {
                tracing::error!(%err, "server closed");
            }
        });
    }

    let local_addr = listener.local_addr()?;
    let log_ips = server.log_ips;

    match mode {
        SecurityMode::Insecure => {
            if let Some(proxy_listeners) = proxy_listeners {
                for (domain, listener) in proxy_listeners {
                    let local_addr = listener.local_addr()?;

                    if let Some((router, _)) = server.proxies.get(&domain) {
                        span.in_scope(|| {
                            tracing::info!(domain = %domain, server = %"proxy", addr = %local_addr, provision = %"none", "listening");
                        });

                        let service = router.clone();

                        tokio::spawn(async move {
                            if let Err(err) = axum::serve(
                                listener,
                                service.into_make_service_with_connect_info::<SocketAddr>(),
                            )
                            .with_graceful_shutdown(signal())
                            .await
                            {
                                tracing::error!(%err, "server closed");
                            }
                        });
                    }
                }
            }

            span.in_scope(|| {
                tracing::info!(%domain, server = %"primary", addr = %local_addr, provision = %"none", "listening");
            });

            let service = server.service.clone();

            axum::serve(
                listener,
                service.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(signal())
            .await?;

            Ok(())
        }
        SecurityMode::Secure(cert_dir_path, provision) => {
            let span_clone = span.clone();

            let (signal_tx, signal_rx) = watch::channel(());
            let (close_tx, close_rx) = watch::channel(());

            tokio::spawn(async move {
                signal().await;

                span_clone.in_scope(|| {
                    tracing::warn!("graceful shutdown");
                });

                drop(signal_rx);
            });

            match provision {
                ProvisionMode::SelfSigned | ProvisionMode::Custom => {
                    let rustls_config;

                    if provision == ProvisionMode::SelfSigned {
                        let cert_dir_path = cert_dir_path.as_ref();

                        ordinary_server_utils::generate_self_signed_loopback_certs(cert_dir_path)?;

                        rustls_config = rustls_server_config_from_paths(
                            cert_dir_path.join("key.pem"),
                            cert_dir_path.join("crt.pem"),
                        )?;
                    } else if let Some((key_name, cert_name)) =
                        server.config.app_tls_from_secrets(host)
                    {
                        let key_secret = server.state.storage.secrets.get(&key_name)?;
                        let cert_secret = server.state.storage.secrets.get(&cert_name)?;

                        rustls_config = rustls_server_config_from_bytes(
                            key_secret.as_ref(),
                            cert_secret.as_ref(),
                        )?;
                    } else if let Some((key_path, cert_path)) = server.config.app_tls_from_fs(host)
                    {
                        rustls_config = rustls_server_config_from_paths(key_path, cert_path)?;
                    } else {
                        bail!("no valid cert configuration");
                    }

                    if let Some(proxy_listeners) = proxy_listeners {
                        let rustls_config = rustls_config.clone();

                        let signal_tx = signal_tx.clone();
                        let close_rx = close_rx.clone();
                        let span_clone = span.clone();

                        for (domain, listener) in proxy_listeners {
                            let local_addr = listener.local_addr()?;
                            let span_clone = span_clone.clone();

                            if let Some((router, _)) = server.proxies.get(&domain) {
                                let tls_acceptor = TlsAcceptor::from(rustls_config.clone());
                                span_clone.in_scope(|| {
                                    tracing::info!(domain = %domain, server = %"proxy", addr = %local_addr, %provision, "listening");
                                });

                                let service = router.clone();

                                let signal_tx = signal_tx.clone();
                                let close_rx = close_rx.clone();

                                tokio::spawn(async move {
                                    loop {
                                        let span = span_clone.clone();
                                        if let Ok((cnx, addr)) = tokio::select! {
                                            conn = listener.accept() => conn,
                                            () = signal_tx.closed() => {
                                                span.in_scope(|| {
                                                    tracing::warn!("not accepting new connections");
                                                });
                                                break;
                                            }
                                        } {
                                            let tower_service = service.clone();
                                            let tls_acceptor = tls_acceptor.clone();

                                            let signal_tx = signal_tx.clone();
                                            let close_rx = close_rx.clone();

                                            tokio::spawn(async move {
                                                // todo: determine a better timeout
                                                let deadline = tokio::time::Instant::now()
                                                    + Duration::from_secs(3);

                                                match tokio::time::timeout_at(
                                                    deadline,
                                                    tls_acceptor.accept(cnx),
                                                )
                                                .await
                                                {
                                                    Ok(stream) => {
                                                        let stream = match stream {
                                                            Ok(stream) => TokioIo::new(stream),
                                                            Err(err) => {
                                                                span.in_scope(|| {
                                                                    if log_ips {
                                                                        let ip = get_mapped_ip_for_addr(
                                                                            &addr
                                                                        );

                                                                        tracing::warn!(%ip, port = addr.port(), %err, "accept");
                                                                    } else {
                                                                        tracing::warn!(%err, "accept");
                                                                    }
                                                                });

                                                                return;
                                                            }
                                                        };

                                                        handle_stream(
                                                            &span,
                                                            None,
                                                            tower_service,
                                                            addr,
                                                            stream,
                                                            &signal_tx,
                                                            &close_rx,
                                                            None,
                                                        )
                                                        .await;
                                                    }
                                                    Err(_) => {
                                                        span.in_scope(|| {
                                                            if log_ips {
                                                                let ip = get_mapped_ip_for_addr(
                                                                    &addr
                                                                );

                                                                tracing::warn!(%ip, port = addr.port(), "timeout");
                                                            } else {
                                                                tracing::warn!("timeout");
                                                            }
                                                        });
                                                    }
                                                }
                                            });
                                        }
                                    }
                                });
                            }
                        }
                    }

                    let tls_acceptor = TlsAcceptor::from(rustls_config);
                    span.in_scope(|| {
                        tracing::info!(%domain, server = %"primary", addr = %local_addr, %provision, "listening");
                    });

                    loop {
                        let span = span.clone();
                        let (cnx, addr) = tokio::select! {
                            conn = listener.accept() => conn?,
                            () = signal_tx.closed() => {
                                span.in_scope(|| {
                                   tracing::warn!("not accepting new connections");
                                });
                                break;
                            }
                        };

                        let tower_service = server.service.clone();
                        let tls_acceptor = tls_acceptor.clone();

                        let signal_tx = signal_tx.clone();
                        let close_rx = close_rx.clone();

                        tokio::spawn(async move {
                            // todo: determine a better timeout
                            match timeout(Duration::from_secs(3), tls_acceptor.accept(cnx)).await {
                                Ok(stream) => {
                                    let stream = match stream {
                                        Ok(stream) => TokioIo::new(stream),
                                        Err(err) => {
                                            span.in_scope(|| {
                                                if log_ips {
                                                    let ip = get_mapped_ip_for_addr(
                                                        &addr
                                                    );

                                                    tracing::warn!(%ip, port = addr.port(), %err, "accept");
                                                } else {
                                                    tracing::warn!(%err, "accept");
                                                }
                                            });

                                            return;
                                        }
                                    };

                                    handle_stream(
                                        &span,
                                        None,
                                        tower_service,
                                        addr,
                                        stream,
                                        &signal_tx,
                                        &close_rx,
                                        None,
                                    )
                                    .await;
                                }
                                Err(_) => {
                                    span.in_scope(|| {
                                        if log_ips {
                                            let ip = get_mapped_ip_for_addr(&addr);

                                            tracing::warn!(%ip, port = addr.port(), "timeout");
                                        } else {
                                            tracing::warn!("timeout");
                                        }
                                    });
                                }
                            }
                        });
                    }
                }
                ProvisionMode::LetsEncryptStaging | ProvisionMode::LetsEncryptProduction => {
                    let (state, challenge_rustls_config, default_rustls_config) =
                        if let Some(acme_config) = acme_config
                            && let Some(server_config) = server_config
                        {
                            (None, acme_config, server_config)
                        } else {
                            let contacts = server
                                .config
                                .contacts
                                .as_ref()
                                .unwrap_or(&vec![])
                                .iter()
                                .map(|c| format!("mailto:{c}"))
                                .collect::<Vec<String>>();

                            let cache_path = Path::new(cert_dir_path.as_ref()).join("cache");

                            let mut domains = vec![domain.to_string()];

                            if let Some(cnames) = &server.config.cnames(host) {
                                for cname in cnames {
                                    domains.push(cname.to_owned());
                                }

                                if let Some(http_config) = &server.config.http
                                    && let Some(proxies) = &http_config.proxies
                                {
                                    for proxy in proxies {
                                        if let Some(custom_domain) = &proxy.domain {
                                            domains.push(custom_domain.to_owned());
                                        }
                                    }
                                }
                            }

                            let provider = Arc::new(ring::default_provider());

                            let client_config = Arc::new(
                                ClientConfig::builder_with_provider(provider.clone())
                                    .with_safe_default_protocol_versions()?
                                    .with_platform_verifier()?
                                    .with_no_client_auth(),
                            );

                            let state = AcmeConfig::new_with_client_config(domains, client_config)
                                .contact(contacts)
                                .cache_option(Some(DirCache::new(cache_path)))
                                .directory_lets_encrypt(
                                    provision == ProvisionMode::LetsEncryptProduction,
                                )
                                .state();

                            let challenge_rustls_config = state.challenge_rustls_config();

                            let mut default_rustls_config =
                                ServerConfig::builder_with_provider(provider)
                                    .with_safe_default_protocol_versions()?
                                    .with_no_client_auth()
                                    .with_cert_resolver(state.resolver());

                            default_rustls_config.alpn_protocols =
                                vec![b"h2".to_vec(), b"http/1.1".to_vec()];

                            let default_rustls_config = Arc::new(default_rustls_config);

                            (Some(state), challenge_rustls_config, default_rustls_config)
                        };

                    let acme_span = span.in_scope(|| {
                        let cnames_list = server.config.cnames(host).unwrap_or_default();

                        #[cfg(tracing_unstable)]
                        let cnames = tracing::field::valuable(&cnames_list);
                        #[cfg(not(tracing_unstable))]
                        let cnames = tracing::field::debug(&cnames_list);

                        tracing::info_span!(
                            "acme",
                            %domain,
                            cnames,
                            %provision
                        )
                    });

                    if let Some(state) = state {
                        ordinary_server_utils::acme_task(
                            acme_span.clone(),
                            state,
                            signal_tx.clone(),
                            None,
                        );
                    }

                    span.in_scope(|| {
                        tracing::info!(%domain, server = %"primary", addr = %local_addr, %provision, "listening");
                    });

                    let domain = domain_string.clone();

                    loop {
                        let span = span.clone();

                        let (cnx, addr) = tokio::select! {
                            conn = listener.accept() => conn?,
                            () = signal_tx.closed() => {
                                span.in_scope(|| {
                                   tracing::warn!("not accepting new connections");
                                });
                                break;
                            }
                        };

                        let tower_service = server.service.clone();
                        let proxies = server.proxies.clone();

                        let challenge_rustls_config = challenge_rustls_config.clone();
                        let default_rustls_config = default_rustls_config.clone();
                        let acme_span = acme_span.clone();
                        let cnames = cnames.clone();
                        let signal_tx = signal_tx.clone();
                        let close_rx = close_rx.clone();
                        let domain = domain.clone();

                        tokio::spawn(async move {
                            // todo: determine a better timeout
                            let deadline = tokio::time::Instant::now() + Duration::from_secs(3);

                            match tokio::time::timeout_at(
                                deadline,
                                LazyConfigAcceptor::new(Acceptor::default(), cnx),
                            )
                            .await
                            {
                                Ok(start_handshake) => {
                                    let start_handshake = match start_handshake {
                                        Ok(start_handshake) => start_handshake,
                                        Err(err) => {
                                            if log_ips {
                                                let ip = get_mapped_ip_for_addr(&addr);

                                                let tls_span = span.in_scope(|| {
                                                    tracing::error_span!(
                                                        "tls",
                                                        %ip,
                                                        port = addr.port()
                                                    )
                                                });

                                                tls_span
                                                    .in_scope(|| tracing::error!(%err, "accept"));
                                            } else {
                                                let tls_span =
                                                    span.in_scope(|| tracing::error_span!("tls"));

                                                tls_span
                                                    .in_scope(|| tracing::error!(%err, "accept"));
                                            }

                                            return;
                                        }
                                    };

                                    if let Some(sni) = start_handshake.client_hello().server_name()
                                    {
                                        let tls_span = span.in_scope(|| {
                                            if log_ips {
                                                let ip = get_mapped_ip_for_addr(
                                                    &addr
                                                );

                                                tracing::info_span!("tls", %sni, %ip, port = addr.port())
                                            } else {
                                                tracing::info_span!("tls", %sni)
                                            }
                                        });

                                        if sni == *domain || cnames.contains(sni) {
                                            if let Err(err) = handle_handshake(
                                                &tls_span,
                                                &acme_span,
                                                sni.to_owned(),
                                                start_handshake,
                                                tower_service,
                                                addr,
                                                Some(challenge_rustls_config),
                                                default_rustls_config,
                                                &signal_tx,
                                                &close_rx,
                                                None,
                                                deadline,
                                            )
                                            .await
                                            {
                                                tls_span.in_scope(|| {
                                                    tracing::error!(%err, "handshake");
                                                });
                                            }
                                        } else if let Some(proxy_service) = proxies.get(sni) {
                                            let proxy_service = proxy_service.0.clone();

                                            if let Err(err) = handle_handshake(
                                                &tls_span,
                                                &acme_span,
                                                sni.to_owned(),
                                                start_handshake,
                                                proxy_service,
                                                addr,
                                                Some(challenge_rustls_config),
                                                default_rustls_config,
                                                &signal_tx,
                                                &close_rx,
                                                None,
                                                deadline,
                                            )
                                            .await
                                            {
                                                tls_span.in_scope(|| {
                                                    tracing::error!(%err, "handshake");
                                                });
                                            }
                                        } else {
                                            tls_span.in_scope(|| tracing::warn!("no match"));
                                        }
                                    } else {
                                        let tls_span = span.in_scope(|| {
                                            if log_ips {
                                                let ip = get_mapped_ip_for_addr(&addr);

                                                tracing::info_span!(
                                                    "tls",
                                                    %ip,
                                                    port = addr.port()
                                                )
                                            } else {
                                                tracing::info_span!("tls")
                                            }
                                        });

                                        tls_span.in_scope(|| tracing::warn!("no sni"));
                                    }
                                }
                                Err(_) => {
                                    if log_ips {
                                        let ip = get_mapped_ip_for_addr(&addr);

                                        let tls_span = span.in_scope(
                                            || tracing::error_span!("tls", %ip, port = addr.port()),
                                        );

                                        tls_span.in_scope(|| tracing::error!("timeout"));
                                    } else {
                                        let tls_span =
                                            span.in_scope(|| tracing::error_span!("tls"));

                                        tls_span.in_scope(|| tracing::error!("timeout"));
                                    }
                                }
                            }
                        });
                    }
                }
            }

            drop(close_rx);
            drop(listener);

            span.in_scope(|| {
                tracing::warn!(
                    "waiting for {} task(s) to finish",
                    close_tx.receiver_count()
                );
            });
            close_tx.closed().await;

            Ok(())
        }
    }
}
