// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::auth::AccountLockManager;
use crate::server::openapi::ApiDoc;
use crate::server::{OrdinaryHostServer, OrdinaryHostServerState, ProvisionMode, Server, ops};
use aes_gcm::aead::rand_core::UnwrapErr;
use anyhow::bail;
use axum::Router;
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::middleware::Next;
use axum::response::{Redirect, Response};
use axum::routing::{delete, get, post, put};
use getrandom::SysRng;
use hashbrown::{HashMap, HashSet};
use hyper::header::{CONTENT_SECURITY_POLICY, CONTENT_TYPE};
use ordinary_config::{DEFAULT_ALT_HTTP_PORT, DEFAULT_ALT_HTTPS_PORT, RedactedHashAlg};
use ordinary_server_utils::metrics::setup_metrics;
use ordinary_server_utils::middleware::{ServiceKind, apply_common_middleware};
use ordinary_server_utils::tcp::{
    ListenerProto, get_conn_span, get_handshake_and_deadline, get_listener_span,
    handle_tls_handshake,
};
use ordinary_server_utils::{
    GMT_FORMAT, REPORTING_ENDPOINTS, SecurityMode, WrappedRedactedHashingAlg,
    build_lets_encrypt_tls, get_host_fwd, get_no_decompression_reqwest_client, redirect_service,
    reports, rustls_server_config_from_paths, shutdown_signal, start_local_certs,
};
use parking_lot::{Mutex, RwLock};
use std::future::ready;
use std::net::{Ipv6Addr, SocketAddr};
use std::path::Path;
use std::process;
use std::sync::Arc;
use std::time::Duration;
use sysinfo::{Pid, System};
use time::UtcDateTime;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tower::ServiceBuilder;
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::timeout::TimeoutLayer;
use tracing::{Instrument, Span};
use utoipa::OpenApi;
use utoipa_swagger_ui::{Config, SwaggerUi};
use x25519_dalek::{PublicKey, StaticSecret};

#[expect(
    clippy::too_many_arguments,
    clippy::fn_params_excessive_bools,
    clippy::too_many_lines
)]
pub async fn start<P, F>(
    server: &OrdinaryHostServer,
    server_span: Span,
    mode: SecurityMode<P>,
    listener: TcpListener,
    secure_cookies: bool,
    log_headers: bool,
    log_ips: bool,
    log_sizes: bool,
    redirect_listener: Option<TcpListener>,
    dedicated_ports: bool,
    stored_logs: bool,
    redacted_hash: Option<RedactedHashAlg>,
    openapi: bool,
    swagger: bool,
    signal: fn() -> F,
    danger_dns_no_verify: bool,
) -> anyhow::Result<()>
where
    P: AsRef<Path> + std::clone::Clone,
    F: Future<Output = ()> + Send + 'static,
{
    let pid = process::id();

    let start_span = tracing::info_span!(
        "start",
        pid,
        domain = %server.config.domain
    );

    let server_span_clone = server_span.clone();
    let server_span_clone2 = server_span.clone();
    let server_span_clone3 = server_span.clone();

    let host_domain_clone = server.config.domain.clone();
    let host_domain_clone2 = server.config.domain.clone();

    let limits = simd_json::to_string(&server.config.limits)?;
    let extensions = simd_json::to_string(&server.config.extensions)?;

    let system = System::new_all();

    let account_lock_manager = Arc::new(AccountLockManager::new(&server.env)?);
    let mode_clone = mode.clone();

    let mut proxied_metrics = HashMap::new();

    for proxied_metric in &server.config.proxied_metrics {
        proxied_metrics.insert(proxied_metric.name.clone(), proxied_metric.clone());
    }

    let reqwest_client = get_no_decompression_reqwest_client()?;

    let secure = !matches!(mode, SecurityMode::Insecure);

    let oidc_http_client = ordinary_auth::oidc::http_client()?;

    let oidc_redirect_proto = if secure { "s" } else { "" };
    let oidc_loopback_redirect_url = {
        let port = if secure {
            server.config.https_port.unwrap_or(DEFAULT_ALT_HTTPS_PORT)
        } else {
            server.config.http_port.unwrap_or(DEFAULT_ALT_HTTP_PORT)
        };

        format!("http{oidc_redirect_proto}://127.0.0.1:{port}/oidc")
    };
    let oidc_redirect_url = format!("http{oidc_redirect_proto}://{}/oidc", server.config.domain);

    let mut rng = UnwrapErr(SysRng);
    let static_secret = StaticSecret::random_from_rng(&mut rng);
    let public_key = PublicKey::from(&static_secret);

    let (signal_tx, signal_rx) = watch::channel(());
    let (close_tx, close_rx) = watch::channel(());

    let state = start_span.in_scope(|| {
        tracing::debug!("initializing API server state");
        anyhow::Ok(Arc::new(OrdinaryHostServerState {
            domain: server.config.domain.clone(),
            app_domains: Arc::new(server.config.limits.app_domains.clone()),
            secure,
            secure_cookies,
            log_headers,
            log_ips,
            log_sizes,
            auth: server.auth.clone(),
            storage: server.storage.clone(),
            servers: server.servers.clone(),
            host_dir: server.host_dir.clone(),
            apps_dir: server.apps_dir.clone(),
            dbs: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
            provision_mode: match mode_clone {
                SecurityMode::Insecure => None,
                SecurityMode::Secure(_, provision) => Some(provision.clone()),
            },
            dedicated_ports,
            server_span: server_span.clone(),
            monitor: server.monitor.clone(),
            metrics: Arc::new(setup_metrics(signal_tx.clone())?),
            stored_logs,
            limits_string: limits,
            extensions_string: extensions,
            config: Arc::new(tokio::sync::RwLock::new(server.config.clone())),

            signal_tx: Arc::new(RwLock::new(None)),
            close_rx: Arc::new(RwLock::new(None)),

            privileged_domains: server
                .config
                .limits
                .privileged_domains
                .iter()
                .cloned()
                .collect::<HashSet<_>>(),

            pid: Pid::from(pid as usize),
            system: Arc::new(Mutex::new(system)),
            account_lock_manager,

            danger_dns_no_verify,

            proxied_metrics,
            reqwest_client,
            oidc_http_client,
            oidc_redirect_url,
            oidc_loopback_redirect_url,

            dh_keypair: (static_secret, public_key),
        }))
    })?;

    tracing::debug!("initializing shared cache header values");
    let redacted_hash = if let Some(redacted_hash) = redacted_hash {
        Arc::new(Some(WrappedRedactedHashingAlg(redacted_hash)))
    } else {
        Arc::new(None)
    };

    let redacted_hash_clone1 = redacted_hash.clone();

    let reporting_endpoints = format!(
        "csp=\"http{}://{}/reports/csp\"",
        if state.secure { "s" } else { "" },
        server.config.domain
    );
    let reporting_endpoints = HeaderValue::from_str(reporting_endpoints.as_str())?;

    let last_modified = UtcDateTime::now();

    let last_modified_string = last_modified.format(&GMT_FORMAT)?;
    let last_modified_header = HeaderValue::from_str(last_modified_string.as_str())?;

    tracing::debug!("building shared cache layers");
    let ordinaryd_resource_layers = ServiceBuilder::new()
        .layer(axum::middleware::from_fn(
            move |req_headers: HeaderMap, request: axum::extract::Request, next: Next| {
                ordinary_server_utils::middleware::http_cache_middleware(
                    last_modified,
                    last_modified_header.clone(),
                    req_headers,
                    request,
                    next,
                )
            },
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::EXPIRES,
            |_: &Response<_>| {
                let future = UtcDateTime::now() + time::Duration::minutes(10);

                if let Ok(formatted) = future.format(&GMT_FORMAT)
                    && let Ok(expires) = HeaderValue::from_str(formatted.as_str())
                {
                    return Some(expires);
                }

                None
            },
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::VARY,
            HeaderValue::from_static(header::ACCEPT_ENCODING.as_str()),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            REPORTING_ENDPOINTS,
            move |res: &Response<_>| {
                if let Some(content_type) = res.headers().get(CONTENT_TYPE)
                    && matches!(
                        content_type.as_bytes(),
                        b"text/html" | b"text/html; charset=utf-8"
                    )
                {
                    return Some(reporting_endpoints.clone());
                }

                None
            },
        ));

    let mut service = Router::new();

    if swagger {
        tracing::debug!("initializing Swagger docs");

        // todo: rapidoc
        // todo: scalar
        // todo: redoc

        let swagger_router: Router<Arc<OrdinaryHostServerState>> = SwaggerUi::new("/swagger")
            .config(Config::from("/openapi"))
            .into();

        let csp_value = format!(
            "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src https://img.shields.io;{} report-to csp",
            if state.secure {
                " upgrade-insecure-requests;"
            } else {
                ""
            }
        );

        let csp_header = HeaderValue::from_str(csp_value.as_str())?;

        service = service.merge(
            swagger_router.route_layer(ordinaryd_resource_layers.clone().layer(
                SetResponseHeaderLayer::if_not_present(CONTENT_SECURITY_POLICY, csp_header),
            )),
        );
    }

    if swagger || openapi {
        tracing::debug!("initializing OpenAPI docs");

        let api = ApiDoc::openapi().to_json()?;

        service = service.route(
            "/openapi",
            get(|| ready((StatusCode::OK, [(CONTENT_TYPE, "application/json")], api)))
                .route_layer(ordinaryd_resource_layers.clone()),
        );
    }

    if !server.config.proxied_metrics.is_empty() {
        tracing::debug!("setting up proxied metrics");

        service = service.route("/v1/metrics/{service}", get(ops::root::metrics));
    }

    if server.config.console {
        let config = state.config.read().await;

        let mut console_router = super::console::setup_routes(
            &config.domain,
            swagger,
            config.invite_token_link.as_deref().unwrap_or("/"),
            state.secure,
            config.oidc.clone().unwrap_or_default(),
        )?;
        console_router = console_router.route_layer(ordinaryd_resource_layers.clone());
        service = service.merge(console_router);
    }

    tracing::debug!("setting up CSP reports");
    let reports_router = reports::setup_routes("/reports/csp");
    service = service.merge(reports_router);

    tracing::debug!("setting up base service");
    let service = service
        // healthcheck
        .route("/healthz", get(ops::builtins::health))
        // limits config
        .route(
            "/v1/limits",
            get(ops::builtins::limits).route_layer(ordinaryd_resource_layers.clone()),
        )
        // extensions config
        .route(
            "/v1/extensions",
            get(ops::extensions::list).route_layer(ordinaryd_resource_layers.clone()),
        )
        // auth ops
        .route("/v1/accounts/oidc/start", post(ops::accounts::oidc::start))
        .route(
            "/v1/accounts/oidc/finish",
            post(ops::accounts::oidc::finish),
        )
        .route(
            "/v1/accounts/registration/start",
            post(ops::accounts::registration_start),
        )
        .route(
            "/v1/accounts/registration/finish",
            post(ops::accounts::registration_finish),
        )
        .route("/v1/accounts/login/start", post(ops::accounts::login_start))
        .route(
            "/v1/accounts/login/finish",
            post(ops::accounts::login_finish),
        )
        .route("/v1/accounts/access", get(ops::accounts::access_get))
        .route("/v1/accounts/logout", put(ops::accounts::logout))
        // reset password
        .route(
            "/v1/accounts/password/reset/login/start",
            post(ops::accounts::password_reset_login_start),
        )
        .route(
            "/v1/accounts/password/reset/login/finish",
            post(ops::accounts::password_reset_login_finish),
        )
        .route(
            "/v1/accounts/password/reset/registration/start",
            post(ops::accounts::password_reset_registration_start),
        )
        .route(
            "/v1/accounts/password/reset/registration/finish",
            post(ops::accounts::password_reset_registration_finish),
        )
        // forgot password
        .route(
            "/v1/accounts/password/forgot/start",
            post(ops::accounts::password_forgot_start),
        )
        .route(
            "/v1/accounts/password/forgot/finish",
            post(ops::accounts::password_forgot_finish),
        )
        // reset totp mfa
        .route(
            "/v1/accounts/mfa/totp/reset/start",
            post(ops::accounts::mfa_reset_totp_start),
        )
        .route(
            "/v1/accounts/mfa/totp/reset/finish",
            post(ops::accounts::mfa_reset_totp_finish),
        )
        // lost totp mfa
        .route(
            "/v1/accounts/mfa/totp/lost/start",
            post(ops::accounts::mfa_lost_totp_start),
        )
        .route(
            "/v1/accounts/mfa/totp/lost/finish",
            post(ops::accounts::mfa_lost_totp_finish),
        )
        // delete account
        .route(
            "/v1/accounts/delete/start",
            post(ops::accounts::account_delete_start),
        )
        .route(
            "/v1/accounts/delete/finish",
            post(ops::accounts::account_delete_finish),
        )
        // reset recovery codes
        .route(
            "/v1/accounts/recovery-codes/reset/start",
            post(ops::accounts::recovery_reset_codes_start),
        )
        .route(
            "/v1/accounts/recovery-codes/reset/finish",
            post(ops::accounts::recovery_reset_codes_finish),
        )
        // root ops
        .route("/v1/deploy", get(ops::deploy::deploy))
        .route("/v1/extensions", put(ops::extensions::upload))
        .route("/v1/apps", get(ops::app::list))
        .route("/v1/logs/metadata", get(ops::root::log_files_metadata))
        .route("/v1/logs/files/{file}", get(ops::root::log_files))
        .route("/v1/info", get(ops::root::info))
        .route("/v1/moderation/lock", post(ops::root::lock))
        .route("/v1/moderation/unlock", post(ops::root::unlock))
        .route("/v1/keys/dh/public", get(ops::keys::host_dh_public_key))
        .route("/v1/secrets", put(ops::secrets::host_store))
        // admin ops
        .route("/v1/accounts/invite", get(ops::accounts::invite))
        .route("/v1/accounts", get(ops::accounts::list))
        .route("/v1/accounts", delete(ops::accounts::delete))
        // app account ops
        .route("/v1/app/accounts/invite", get(ops::app::invite))
        .route("/v1/app/accounts", get(ops::app::accounts_list))
        // app ops
        .route("/v1/app/extensions", get(ops::extensions::app_list))
        .route(
            "/v1/app/extensions/bin/{name}",
            get(ops::extensions::app_bin),
        )
        .route("/v1/app/deploy", put(ops::app::deploy))
        .route("/v1/app/migrate", put(ops::app::migrate))
        .route("/v1/app/bridge", put(ops::app::bridge))
        .route("/v1/app/kill", put(ops::app::kill))
        .route("/v1/app/restart", post(ops::app::restart))
        .route("/v1/app/erase", delete(ops::app::erase))
        .route("/v1/app/logs/metadata", get(ops::app::log_files_metadata))
        .route("/v1/app/logs/files/{file}", get(ops::app::log_files))
        // app key ops
        .route("/v1/app/keys/dh/public", get(ops::keys::app_dh_public_key))
        // app secret ops
        .route("/v1/app/secrets", put(ops::secrets::app_store))
        // app assets ops
        .route("/v1/app/assets", put(ops::assets::write))
        .route("/v1/app/assets", delete(ops::assets::delete))
        // app function ops
        .route("/v1/app/functions", put(ops::functions::upload))
        // app database ops
        .route(
            "/v1/app/database/models/items",
            put(ops::database::item_put),
        )
        .route(
            "/v1/app/database/models/items",
            get(ops::database::items_list),
        )
        .fallback(|| async { StatusCode::NOT_FOUND });

    tracing::debug!("applying common middleware");
    let mut service = apply_common_middleware(
        service,
        &state.clone(),
        Some(&server_span_clone),
        Some(host_domain_clone.clone()),
        log_headers,
        redacted_hash.clone(),
        ServiceKind::Host,
        Some(host_domain_clone2.clone()),
    )
    .layer(ServiceBuilder::new().layer(TimeoutLayer::with_status_code(
        StatusCode::REQUEST_TIMEOUT,
        Duration::from_secs(10),
    )));

    if state.secure {
        service = service.layer(SetResponseHeaderLayer::if_not_present(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000"),
        ));
    }

    if let Some(metrics) = &server.config.metrics
        && let Some(metrics_port) = &metrics.port
    {
        let service = Router::new().route("/metrics", get(ops::metrics::metrics));

        let service = apply_common_middleware(
            service,
            &state,
            Some(&server_span_clone),
            Some(host_domain_clone),
            log_headers,
            redacted_hash,
            ServiceKind::Metrics,
            Some(host_domain_clone2),
        );

        let metrics_listener = TcpListener::bind((Ipv6Addr::UNSPECIFIED, *metrics_port)).await?;
        tracing::info!(
            "metrics server listening on {}",
            metrics_listener.local_addr()?
        );

        tokio::spawn(async move {
            if let Err(err) = axum::serve(
                metrics_listener,
                service.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(shutdown_signal())
            .await
            {
                tracing::error!(%err, "server closed");
            }
        });
    }

    if let Some(listener) = redirect_listener {
        // todo: handle connections on the redirect listener
        // todo: such that a gauge!() can track TCP connections

        let host_domain = server.config.domain.clone();
        let host_domain_clone = host_domain.clone();

        let local_addr = listener.local_addr()?;
        let state_clone = state.clone();

        tracing::debug!("spawning redirect server");
        tokio::spawn(async move {
            use axum::extract::State;

            let span = server_span_clone3;

            span.in_scope(|| tracing::info!(server = %"redirect", addr = %local_addr, "listening"));

            let handler = async move |uri: Uri,
                                      headers: HeaderMap,
                                      State(state): State<Arc<OrdinaryHostServerState>>|
                        -> Result<Redirect, StatusCode> {
                // todo: handle localhost redirecting

                if let Some(host) = get_host_fwd(&headers, &uri, None) {
                    if host == host_domain
                        && let Some(path_and_query) = uri.path_and_query()
                    {
                        return Ok(Redirect::permanent(&format!(
                            "https://{host_domain}{}",
                            path_and_query.as_str()
                        )));
                    }

                    let apps = state.servers.read().await;

                    if apps.get(&0).is_some_and(|map| map.contains_key(host))
                        && let Some(path_and_query) = uri.path_and_query()
                    {
                        return Ok(Redirect::permanent(&format!(
                            "https://{host}{}",
                            path_and_query.as_str()
                        )));
                    }
                }

                Err(StatusCode::NOT_FOUND)
            };

            let service = redirect_service(
                &span,
                redacted_hash_clone1,
                log_headers,
                handler,
                state_clone,
                Some(host_domain_clone),
            );

            if let Err(err) = axum::serve(
                listener,
                service.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(shutdown_signal())
            .await
            {
                tracing::error!(%err, "server closed");
            }
        });
    }

    let local_addr = listener.local_addr()?;

    let span = server_span_clone2;

    {
        let mut signal_tx_lock = state.signal_tx.write();
        *signal_tx_lock = Some(signal_tx.clone());

        let mut close_rx_lock = state.close_rx.write();
        *close_rx_lock = Some(close_rx.clone());
    }

    match mode {
        SecurityMode::Insecure => {
            async {
                tracing::debug!("starting apps");
                Box::pin(crate::server::apps::start(&server.apps_dir, &state)).await;
            }
            .instrument(span.clone())
            .await;

            span.in_scope(|| {
                tracing::info!(
                    server = %"primary",
                    addr = %local_addr,
                    provision = %"none",
                    "listening"
                );
            });

            axum::serve(
                listener,
                service.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(signal())
            .await?;
        }
        SecurityMode::Secure(cert_dir_path, provision) => {
            let span_clone = span.clone();

            let signal_tx_clone = state.signal_tx.clone();

            tokio::spawn(async move {
                signal().await;

                span_clone.in_scope(|| {
                    tracing::warn!("graceful shutdown");
                });

                {
                    let mut signal_tx_lock = signal_tx_clone.write();
                    *signal_tx_lock = None;
                }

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
                    } else if let Some((key_path, cert_path)) =
                        server.config.tls_key_and_cert_paths()
                    {
                        rustls_config = rustls_server_config_from_paths(key_path, cert_path)?;
                    } else {
                        bail!("no valid cert configuration");
                    }

                    async {
                        tracing::debug!("starting apps");
                        Box::pin(crate::server::apps::start(&server.apps_dir, &state)).await;
                    }
                    .instrument(span.clone())
                    .await;

                    let listener_span = get_listener_span(&span, &local_addr, &ListenerProto::Tcp);

                    listener_span.in_scope(|| {
                        tracing::info!(%provision, "listening");
                    });

                    start_local_certs(
                        &listener,
                        log_ips,
                        &service,
                        &signal_tx,
                        &close_rx,
                        rustls_config,
                        &listener_span,
                    )
                    .await?;
                }
                ProvisionMode::LetsEncryptStaging | ProvisionMode::LetsEncryptProduction => {
                    let contacts = server
                        .config
                        .contacts
                        .clone()
                        .unwrap_or_default()
                        .iter()
                        .map(|c| format!("mailto:{c}"))
                        .collect::<Vec<String>>();

                    let (acme_state, challenge_rustls_config, default_rustls_config) =
                        build_lets_encrypt_tls(
                            cert_dir_path,
                            &provision,
                            std::slice::from_ref(&server.config.domain),
                            contacts,
                        )?;

                    let host_domain_clone = server.config.domain.clone();
                    let span_clone = span.clone();

                    let acme_span = span_clone.in_scope(|| {
                        tracing::info_span!(
                            "acme",
                            domain = %host_domain_clone,
                            %provision,
                        )
                    });

                    async {
                        tracing::debug!("starting apps");
                        Box::pin(crate::server::apps::start(&server.apps_dir, &state)).await;
                    }
                    .instrument(span.clone())
                    .await;

                    ordinary_server_utils::acme_task(
                        acme_span.clone(),
                        acme_state,
                        signal_tx.clone(),
                        None,
                    );

                    let port = local_addr.port();

                    let listener_span =
                        get_listener_span(&span_clone, &local_addr, &ListenerProto::Tcp);

                    listener_span.in_scope(|| {
                        tracing::info!(
                            %provision,
                            "listening"
                        );
                    });

                    let host_domain = Arc::new(server.config.domain.clone());

                    loop {
                        let fut = tokio::select! {
                            conn = listener.accept() => conn,
                            () = signal_tx.closed() => {
                                listener_span.in_scope(|| {
                                   tracing::warn!("not accepting new connections");
                                });
                                break;
                            }
                        };

                        let (cnx, addr) = match fut {
                            Ok(res) => res,
                            Err(err) => {
                                let tls_span = get_conn_span(log_ips, &listener_span, None, None);

                                tls_span.in_scope(|| {
                                    tracing::warn!(%err, "failed");
                                });

                                continue;
                            }
                        };

                        let tower_service = service.clone();
                        let acme_span = acme_span.clone();

                        let challenge_rustls_config = challenge_rustls_config.clone();
                        let default_rustls_config = default_rustls_config.clone();

                        let host_domain = host_domain.clone();
                        let servers = server.servers.clone();

                        let signal_tx = signal_tx.clone();
                        let close_rx = close_rx.clone();

                        let listener_span = listener_span.clone();

                        tokio::spawn(async move {
                            let Ok((deadline, start_handshake)) =
                                get_handshake_and_deadline(log_ips, cnx, &addr, &listener_span)
                                    .await
                            else {
                                return;
                            };

                            let tls_span = get_conn_span(
                                log_ips,
                                &listener_span,
                                Some(&addr),
                                Some(&start_handshake.client_hello()),
                            );

                            let tls_span_clone = tls_span.clone();

                            async {
                                if let Some(sni) = start_handshake.client_hello().server_name() {
                                    if sni == *host_domain {
                                        if let Err(err) = handle_tls_handshake(
                                            port,
                                            tls_span_clone,
                                            &acme_span,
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
                                            tracing::error!(%err, "handshake");
                                        }
                                    } else {
                                        let servers = servers.read().await;

                                        if let Some(server) =
                                            servers.get(&0).and_then(|map| map.get(sni))
                                        {
                                            match server {
                                                Server::App(app) => {
                                                    let tls_span = get_conn_span(
                                                        app.app.log_ips,
                                                        &listener_span,
                                                        Some(&addr),
                                                        Some(&start_handshake.client_hello()),
                                                    );

                                                    if let Err(err) = app.stream_tx.send((
                                                        start_handshake,
                                                        addr,
                                                        port,
                                                        tls_span,
                                                        deadline,
                                                    )) {
                                                        tracing::error!(%err, "handoff");
                                                    }
                                                }
                                                Server::Proxy(proxy) => {
                                                    let mut terminate_rx_clone =
                                                        proxy.terminate_rx.clone();

                                                    let (
                                                        challenge_rustls_config,
                                                        default_rustls_config,
                                                    ) = if let Some(challenge_rustls_config) =
                                                        &proxy.acme_config
                                                        && let Some(default_rustls_config) =
                                                            &proxy.server_config
                                                    {
                                                        (
                                                            challenge_rustls_config.clone(),
                                                            default_rustls_config.clone(),
                                                        )
                                                    } else {
                                                        (
                                                            challenge_rustls_config,
                                                            default_rustls_config,
                                                        )
                                                    };

                                                    if let Err(err) = handle_tls_handshake(
                                                        port,
                                                        tls_span_clone,
                                                        &acme_span,
                                                        start_handshake,
                                                        proxy.service.clone(),
                                                        addr,
                                                        Some(challenge_rustls_config),
                                                        default_rustls_config,
                                                        &signal_tx,
                                                        &close_rx,
                                                        Some(&mut terminate_rx_clone),
                                                        deadline,
                                                    )
                                                    .await
                                                    {
                                                        tracing::error!(%err, "handshake");
                                                    }
                                                }
                                            }
                                        } else {
                                            tracing::warn!("no match");
                                        }
                                    }
                                } else {
                                    let tls_span =
                                        get_conn_span(log_ips, &listener_span, Some(&addr), None);

                                    tls_span.in_scope(|| {
                                        tracing::warn!("no sni");
                                    });
                                }
                            }
                            .instrument(tls_span)
                            .await;
                        });
                    }
                }
            }

            drop(listener);
        }
    }

    {
        let mut close_rx_lock = state.close_rx.write();
        *close_rx_lock = None;
    }

    drop(close_rx);

    span.in_scope(|| {
        tracing::warn!(
            "waiting for {} task(s) to finish",
            close_tx.receiver_count()
        );
    });

    close_tx.closed().await;

    Ok(())
}
