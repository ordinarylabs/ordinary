// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use axum::Json;
use ordinary_app::server::OrdinaryAppServer;
use ordinary_auth::OrdinaryAuth;
use ordinary_config::{APP_CONFIG_FILENAME, OrdinaryAppConfig, RuntimeMode};
use ordinary_storage::OrdinaryStorage;
use ordinary_storage::saferlmdb::{self, EnvBuilder};
use rand_chacha::rand_core::{Rng, SeedableRng};
use rustls_acme::AcmeState;
use serde::Deserialize;
use std::collections::BTreeMap;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use tokio::net::TcpStream;
use tokio_rustls::StartHandshake;
use tokio_rustls::rustls::ServerConfig;
use tracing::{Instrument, Span};

use crate::PortsResponse;
use crate::server::OrdinaryHostServerState;
use crate::server::openapi::{APP, HOST, ROOT};
use crate::server::ops::{
    LogFilesParams, LogMetadataParams, log_files_helper, log_files_metadata_helper,
};
use crate::server::{Server, WrappedOrdinaryAppServer, WrappedOrdinaryProxyServer};
use anyhow::bail;
use getrandom::{SysRng, rand_core::UnwrapErr};
use hashbrown::HashMap;
use ordinary_app::server::start::ProxyListeners;
use ordinary_monitor::{LOG_FILE_FORMAT, LogFileMetadata, LogLine};
use ordinary_server_utils::tcp::{ConnectionKind, handle_tls_handshake};
use ordinary_server_utils::{ProvisionMode, SecurityMode, build_lets_encrypt_tls};
use ordinary_server_utils::{
    rustls_server_config_from_bytes, rustls_server_config_from_paths, shutdown_signal,
};
use rustc_hash::FxHashMap;
use std::fs;
use std::fs::File;
use std::io::{Error, Write};
use std::net::{Ipv6Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use time::UtcDateTime;
use utoipa::IntoParams;
use x25519_dalek::{PublicKey, StaticSecret};

#[utoipa::path(
    get,
    path = "/app/logs/metadata",
    tags = [ROOT, HOST],
    params(LogMetadataParams),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "log files metadata", body = [LogFileMetadata]),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn log_files_metadata(
    State(state): State<Arc<OrdinaryHostServerState>>,
    Query(query): Query<LogMetadataParams>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("app", domain = %query.domain);
    let span = span.in_scope(|| tracing::info_span!("logs"));

    async {
        match crate::server::auth::check(&state, &headers, 1, query.domain.as_str()) {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        log_files_metadata_helper(&state, &query)
            .await
            .into_response()
    }
    .instrument(span)
    .await
}

#[utoipa::path(
    get,
    path = "/app/logs/files/{file}",
    tags = [ROOT, HOST],
    params(LogFilesParams),
    responses(
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "jsonl log lines compressed with Zstd", body = [LogLine]),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn log_files(
    State(state): State<Arc<OrdinaryHostServerState>>,
    Query(query): Query<LogFilesParams>,
    Path(file_name): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("app", domain = %query.domain);
    let span = span.in_scope(|| tracing::info_span!("logs"));

    async move {
        match crate::server::auth::check(&state, &headers, 1, query.domain.as_str()) {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        log_files_helper(&state, &query, file_name.as_str())
            .await
            .into_response()
    }
    .instrument(span)
    .await
}

#[derive(Deserialize, IntoParams)]
pub struct DeployParams {
    /// overrides if mode=production. does nothing if mode is localhost or staging
    tls_staging: Option<bool>,
}

#[utoipa::path(
    put,
    path = "/app/deploy",
    tag = APP,
    request_body(content = OrdinaryAppConfig, content_type = "application/json"),
    params(DeployParams),
    responses(
        (status = 500, description = "internal error"),
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "deploy application success, return ports if exist", body = PortsResponse),
    ),
    security(
        ("access" = []),
    ),
)]
#[expect(clippy::too_many_lines)]
pub async fn deploy(
    State(state): State<Arc<OrdinaryHostServerState>>,
    headers: HeaderMap,
    Query(DeployParams { tls_staging }): Query<DeployParams>,
    Json(mut config): Json<OrdinaryAppConfig>,
) -> impl IntoResponse {
    let domain = match config.domain(Some(state.domain.as_ref())) {
        Ok(d) => d,
        Err(err) => {
            tracing::error!(%err);
            return (StatusCode::BAD_REQUEST, err.to_string()).into_response();
        }
    };

    let span = tracing::info_span!("app", %domain);

    let cnames_list = config
        .cnames(Some(state.domain.as_ref()))
        .unwrap_or_default();

    let span = span.in_scope(|| {
        #[cfg(tracing_unstable)]
        let span =
            tracing::info_span!("deploy", version = %config.version, cnames = tracing::field::valuable(&cnames_list));
        #[cfg(not(tracing_unstable))]
        let span =
            tracing::info_span!("deploy", version = %config.version, cnames = tracing::field::debug(&cnames_list));

        span
    });

    let Ok(shared_rt) = tokio::runtime::Handle::try_current() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    Box::pin(async {
        match crate::server::auth::check(&state, &headers, 6, &domain) {
            Ok(a) => a,
            Err(err) => return err.into_response(),
        };

        if let Err(err) = config.validate(Some(state.domain.as_ref())) {
            tracing::error!(%err);
            return (StatusCode::BAD_REQUEST, err.to_string()).into_response();
        }

        if !state.danger_dns_no_verify
            && let Err(err) =
                OrdinaryAppServer::verify_custom_domains(&config, Some(state.domain.as_ref())).await
        {
            tracing::error!(%err);
            return (StatusCode::BAD_REQUEST, err.to_string()).into_response();
        }

        let host_config = state.config.read().await;
        if let Err(err) = config.check_config_against_limits(
            Some(state.domain.as_ref()),
            &host_config.limits,
            &state.privileged_domains,
        ) {
            tracing::error!(%err);
            return (StatusCode::BAD_REQUEST, err.to_string()).into_response();
        }

        if let Err(err) = config.load_internal(Some(state.domain.as_ref())) {
            tracing::error!(%err);
            return (StatusCode::BAD_REQUEST, err.to_string()).into_response();
        }

        let app_path = state.apps_dir.join(&domain);

        let mut servers = state.servers.0.write().await;

        let config_path = app_path.join(APP_CONFIG_FILENAME);
        let is_first_deploy = !config_path.exists();

        let (auth, storage) = if is_first_deploy {
            // can be redeployed after being erased so long as the
            // user accounts are still active and not locked
            let erased_path = app_path.join("erased");
            if erased_path.exists()
                && let Err(err) = tokio::fs::remove_file(&erased_path).await
            {
                tracing::error!(%err);
            }

            if state.stored_logs
                && let Some(monitor) = &*state.monitor
            {
                let mut additional_domains = config
                    .cnames(Some(state.domain.as_ref()))
                    .unwrap_or_default();

                if let Some(http_config) = &config.http
                    && let Some(proxies) = &http_config.proxies
                {
                    for proxy in proxies {
                        if let Some(custom_domain) = &proxy.domain {
                            additional_domains.push(custom_domain.clone());
                        }
                    }
                }

                if let Err(err) = monitor.add(domain.as_str(), &additional_domains) {
                    tracing::error!(%err, "failed to add domain to log manager");
                }
            }

            let (auth, storage) = match dbs(&state, &config, &app_path, None).await {
                Ok(value) => value,
                Err(err) => {
                    tracing::error!(%err);
                    return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                }
            };

            (auth, storage)
        } else {
            let killed_path = app_path.join("killed");
            if killed_path.exists()
                && let Err(err) = tokio::fs::remove_file(&killed_path).await
            {
                tracing::error!(%err);
            }

            let dbs = state.dbs.lock().await;
            let Some((_env, auth, storage)) = dbs.get(&domain) else {
                tracing::error!("failed to get dbs for existing app");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };

            (auth.clone(), storage.clone())
        };

        match start(
            &state,
            &config,
            &app_path,
            auth,
            storage,
            state
                .provision_mode
                .as_ref()
                .unwrap_or(&ProvisionMode::SelfSigned)
                .tls_staging_override(tls_staging),
            app_path.join("certs"),
            shared_rt,
            Some(
                state
                    .server_span
                    .clone()
                    .in_scope(|| tracing::info_span!("app", domain = %domain)),
            ),
        )
        .await
        {
            Ok((
                ports_res,
                app,
                terminate_tx,
                terminate_rx,
                stream_tx,
                acme_config,
                server_config,
            )) => {
                if let Some(server) = servers.get(&0).and_then(|s| s.get(&domain))
                    && let Server::App(wrapped_app) = server
                {
                    if let Err(err) = wrapped_app.terminate_tx.send(false) {
                        tracing::error!(%err, "terminate failed");
                    } else {
                        tracing::info!(
                            wrapped_app.port,
                            version = &wrapped_app.app.config.version,
                            "killed"
                        );
                    }
                }

                let Ok(mut config_file) = tokio::fs::File::create(config_path).await else {
                    tracing::error!("failed to create ordinary.json");
                    return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                };

                let ordinary_json = match simd_json::serde::to_vec_pretty(&*app.config) {
                    Ok(oj) => oj,
                    Err(err) => {
                        tracing::error!(%err, "failed to serialize ordinary.json");
                        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                    }
                };

                if let Err(err) = config_file.write_all(&ordinary_json).await {
                    tracing::error!(%err, "failed to write_all ordinary.json");
                    return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                }

                if let Err(err) = config_file.flush().await {
                    tracing::error!(%err, "failed to flush ordinary.json");
                    return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                }

                for (port, routers) in &app.servers.0 {
                    for (domain, router) in routers {
                        let ordinary_app::server::Server::HttpProxy(router) = router else {
                            continue;
                        };

                        if let Some(map) = servers.get_mut(port) {
                            map.insert(
                                domain.clone(),
                                Server::HttpProxy(Arc::new(WrappedOrdinaryProxyServer {
                                    service: (**router).clone(),
                                    terminate_rx: terminate_rx.clone(),
                                    acme_config: acme_config.clone(),
                                    server_config: server_config.clone(),
                                })),
                            );
                        } else {
                            let mut map = HashMap::new();

                            map.insert(
                                domain.clone(),
                                Server::HttpProxy(Arc::new(WrappedOrdinaryProxyServer {
                                    service: (**router).clone(),
                                    terminate_rx: terminate_rx.clone(),
                                    acme_config: acme_config.clone(),
                                    server_config: server_config.clone(),
                                })),
                            );

                            servers.insert(*port, map);
                        }
                    }
                }

                let cnames = app.config.cnames(Some(state.domain.as_ref()));

                let mut rng = UnwrapErr(SysRng);
                let static_secret = StaticSecret::random_from_rng(&mut rng);
                let public_key = PublicKey::from(&static_secret);

                let app = Arc::new(WrappedOrdinaryAppServer {
                    port: ports_res.app.unwrap_or_default(),
                    app,
                    terminate_tx,
                    terminate_rx,
                    stream_tx,
                    dh_keypair: (static_secret, public_key),
                });

                if let Some(map) = servers.get_mut(&0) {
                    if let Some(cnames) = cnames {
                        for cname in cnames {
                            map.insert(cname, Server::App(app.clone()));
                        }
                    }

                    map.insert(domain, Server::App(app));
                }

                if let Some(app_port) = &ports_res.app {
                    #[cfg(tracing_unstable)]
                    let proxy_ports = ports_res
                        .proxies
                        .as_ref()
                        .map(|p| tracing::field::valuable(p));
                    #[cfg(not(tracing_unstable))]
                    let proxy_ports = ports_res.proxies.as_ref().map(|p| tracing::field::debug(p));

                    tracing::info!(app.port = app_port, proxy.ports = proxy_ports, "deployed");
                } else {
                    tracing::info!("deployed");
                }

                (StatusCode::OK, Json(ports_res)).into_response()
            }
            Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        }
    })
    .instrument(span)
    .await
}

#[derive(Deserialize)]
pub struct MigrateBody {
    config: OrdinaryAppConfig,
}

// todo: OpenAPI
pub async fn migrate(
    State(state): State<Arc<OrdinaryHostServerState>>,
    headers: HeaderMap,
    Json(MigrateBody { mut config }): Json<MigrateBody>,
) -> impl IntoResponse {
    let domain = match config.domain(Some(state.domain.as_ref())) {
        Ok(d) => d,
        Err(err) => {
            tracing::error!(%err);
            return (StatusCode::BAD_REQUEST, err.to_string()).into_response();
        }
    };

    let span = tracing::info_span!("app", %domain);
    let span = span.in_scope(|| tracing::info_span!("migrate", version = %config.version));

    async {
        match crate::server::auth::check(&state, &headers, 6, &domain) {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        if let Err(err) = config.validate(Some(state.domain.as_ref())) {
            tracing::error!(%err);
            return (StatusCode::BAD_REQUEST, err.to_string()).into_response();
        }

        let host_config = state.config.read().await;
        if let Err(err) = config.check_config_against_limits(
            Some(state.domain.as_ref()),
            &host_config.limits,
            &state.privileged_domains,
        ) {
            tracing::error!(%err);
            return (StatusCode::BAD_REQUEST, err.to_string()).into_response();
        }

        if let Err(err) = config.load_internal(Some(state.domain.as_ref())) {
            tracing::error!(%err);
            return (StatusCode::BAD_REQUEST, err.to_string()).into_response();
        }

        let servers = state.servers.0.read().await;

        if servers.get(&0).and_then(|map| map.get(&domain)).is_some() {
            // todo: update the app config
            // todo: and rip over all the models and content to reformat them
        }

        StatusCode::OK.into_response()
    }
    .instrument(span)
    .await
}

// todo: OpenAPI
pub async fn list(
    State(state): State<Arc<OrdinaryHostServerState>>,
    headers: HeaderMap,
    _body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("root");
    let span = span.in_scope(|| tracing::info_span!("apps"));
    let span = span.in_scope(|| tracing::info_span!("list"));

    span.in_scope(|| {
        let _domain = match crate::server::auth::check(&state, &headers, 1, "root") {
            Ok(account) => account,
            Err(code) => return (code, Bytes::new()),
        };

        // todo: list apps

        (StatusCode::OK, Bytes::new())
    })
}

// todo: OpenAPI
pub async fn bridge(
    State(state): State<Arc<OrdinaryHostServerState>>,
    headers: HeaderMap,
    Path(domain): Path<String>,
    _body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("app", %domain);
    let span = span.in_scope(|| tracing::info_span!("bridge"));

    span.in_scope(|| {
        let _domain = match crate::server::auth::check(&state, &headers, 7, &domain) {
            Ok(account) => account,
            Err(code) => return (code, Bytes::new()),
        };

        // todo: bridge

        (StatusCode::OK, Bytes::new())
    })
}

#[derive(Deserialize, IntoParams)]
pub struct Params {
    /// project domain
    #[serde(alias = "d")]
    domain: String,
}

#[utoipa::path(
    put,
    path = "/app/kill",
    tag = APP,
    params(Params),
    responses(
        (status = 500, description = "internal error"),
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "application successfully shut down"),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn kill(
    State(state): State<Arc<OrdinaryHostServerState>>,
    Query(Params { domain }): Query<Params>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("app", %domain);
    let span = span.in_scope(|| tracing::info_span!("kill"));

    async {
        match crate::server::auth::check(&state, &headers, 8, &domain) {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        let mut config = None;
        let servers = state.servers.0.read().await;

        if let Some(server) = servers.get(&0).and_then(|map| map.get(&domain))
            && let Server::App(wrapped_app) = server
        {
            let killed_path = state.apps_dir.join(&domain).join("killed");

            match tokio::fs::File::create(&killed_path).await {
                Ok(mut killed_file) => {
                    let Ok(content) = UtcDateTime::now().format(LOG_FILE_FORMAT) else {
                        tracing::error!("failed to format date");
                        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                    };

                    if let Err(err) = killed_file.write_all(content.as_bytes()).await {
                        tracing::error!(%err);
                        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                    }

                    if let Err(err) = killed_file.flush().await {
                        tracing::error!(%err);
                        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                    }
                }
                Err(err) => {
                    tracing::error!(%err);
                    return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                }
            }

            wrapped_app.app.set_killed(true);
            config = Some(wrapped_app.app.config.clone());
        }

        if let Some(config) = config {
            tracing::info!(
                version = %config.version,
                "killed"
            );
        }

        StatusCode::OK.into_response()
    }
    .instrument(span)
    .await
}

#[derive(Deserialize, IntoParams)]
pub struct RestartParams {
    /// project domain
    #[serde(alias = "d")]
    domain: String,
    /// overrides if mode=production. does nothing if mode is localhost or staging
    tls_staging: Option<bool>,
}

#[expect(clippy::too_many_lines)]
#[utoipa::path(
    post,
    path = "/app/restart",
    tag = APP,
    params(RestartParams),
    responses(
        (status = 500, description = "internal error"),
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "restart application success, return list of ports if exist", body = PortsResponse),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn restart(
    State(state): State<Arc<OrdinaryHostServerState>>,
    Query(RestartParams {
        domain: d,
        tls_staging,
    }): Query<RestartParams>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let domain = d;

    let span = tracing::info_span!("app", %domain);
    let span = span.in_scope(|| tracing::info_span!("restart"));

    let Ok(shared_rt) = tokio::runtime::Handle::try_current() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    Box::pin(
        async {
            match crate::server::auth::check(&state, &headers, 8, &domain) {
                Ok(account) => account,
                Err(code) => return code.into_response(),
            };

            let app_path = state.apps_dir.join(&domain);

            let killed_path = app_path.join("killed");

            if killed_path.exists()
                && let Err(err) = tokio::fs::remove_file(&killed_path).await
            {
                tracing::error!(%err);
            }

            let config_path = app_path.join(APP_CONFIG_FILENAME);

            let mut servers = state.servers.0.write().await;
            let dbs = state.dbs.lock().await;

            if let Some((_env, auth, storage)) = dbs.get(&domain)
                && let Ok(mut config_bytes) = tokio::fs::read(&config_path).await
                && let Ok(config) =
                    simd_json::from_slice::<OrdinaryAppConfig>(&mut config_bytes[..])
            {
                match start(
                    &state,
                    &config,
                    &app_path,
                    auth.clone(),
                    storage.clone(),
                    state
                        .provision_mode
                        .as_ref()
                        .unwrap_or(&ProvisionMode::SelfSigned)
                        .tls_staging_override(tls_staging),
                    state.apps_dir.join(&domain).join("certs"),
                    shared_rt,
                    Some(
                        state
                            .server_span
                            .clone()
                            .in_scope(|| tracing::info_span!("app", domain = %domain)),
                    ),
                )
                .await
                {
                    Ok((
                        ports_res,
                        app,
                        terminate_tx,
                        terminate_rx,
                        stream_tx,
                        acme_config,
                        server_config,
                    )) => {
                        if let Some(server) = servers.get(&0).and_then(|map| map.get(&domain))
                            && let Server::App(wrapped_app) = server
                        {
                            if let Err(err) = wrapped_app.terminate_tx.send(false) {
                                tracing::error!(%err, "terminate failed");
                            } else {
                                tracing::info!(
                                    wrapped_app.port,
                                    version = &wrapped_app.app.config.version,
                                    "killed"
                                );
                            }
                        }

                        for (port, routers) in &app.servers.0 {
                            for (domain, router) in routers {
                                let ordinary_app::server::Server::HttpProxy(router) = router else {
                                    continue;
                                };

                                if let Some(map) = servers.get_mut(port) {
                                    map.insert(
                                        domain.clone(),
                                        Server::HttpProxy(Arc::new(WrappedOrdinaryProxyServer {
                                            service: (**router).clone(),
                                            terminate_rx: terminate_rx.clone(),
                                            acme_config: acme_config.clone(),
                                            server_config: server_config.clone(),
                                        })),
                                    );
                                } else {
                                    let mut map = HashMap::new();

                                    map.insert(
                                        domain.clone(),
                                        Server::HttpProxy(Arc::new(WrappedOrdinaryProxyServer {
                                            service: (**router).clone(),
                                            terminate_rx: terminate_rx.clone(),
                                            acme_config: acme_config.clone(),
                                            server_config: server_config.clone(),
                                        })),
                                    );

                                    servers.insert(*port, map);
                                }
                            }
                        }

                        let cnames = app.config.cnames(Some(state.domain.as_ref()));

                        let mut rng = UnwrapErr(SysRng);
                        let static_secret = StaticSecret::random_from_rng(&mut rng);
                        let public_key = PublicKey::from(&static_secret);

                        let app = Arc::new(WrappedOrdinaryAppServer {
                            port: ports_res.app.unwrap_or_default(),
                            app,
                            terminate_tx,
                            terminate_rx,
                            stream_tx,
                            dh_keypair: (static_secret, public_key),
                        });

                        if let Some(map) = servers.get_mut(&0) {
                            if let Some(cnames) = cnames {
                                for cname in cnames {
                                    map.insert(cname, Server::App(app.clone()));
                                }
                            }

                            map.insert(domain, Server::App(app));
                        }

                        if let Some(app_port) = &ports_res.app {
                            #[cfg(tracing_unstable)]
                            let proxy_ports = ports_res
                                .proxies
                                .as_ref()
                                .map(|p| tracing::field::valuable(p));
                            #[cfg(not(tracing_unstable))]
                            let proxy_ports =
                                ports_res.proxies.as_ref().map(|p| tracing::field::debug(p));

                            tracing::info!(
                                app.port = app_port,
                                proxy.ports = proxy_ports,
                                "restarted"
                            );
                        } else {
                            tracing::info!("restarted");
                        }

                        return (StatusCode::OK, Json(ports_res)).into_response();
                    }
                    Err(err) => tracing::error!(%err, "restart failed"),
                }
            }

            StatusCode::NOT_FOUND.into_response()
        }
        .instrument(span),
    )
    .await
}

#[utoipa::path(
    delete,
    path = "/app/erase",
    tag = APP,
    params(Params),
    responses(
        (status = 500, description = "internal error"),
        (status = 401, description = "unauthorized for operation"),
        (status = 200, description = "erase application success"),
    ),
    security(
        ("access" = []),
    ),
)]
pub async fn erase(
    State(state): State<Arc<OrdinaryHostServerState>>,
    Query(Params { domain: d }): Query<Params>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let domain = d;

    let span = tracing::info_span!("app", %domain);
    let span = span.in_scope(|| tracing::info_span!("erase"));

    async {
        match crate::server::auth::check(&state, &headers, 9, &domain) {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        let servers = state.servers.0.read().await;

        if let Some(server) = servers.get(&0).and_then(|map| map.get(&domain))
            && let Server::App(wrapped_app) = server
        {
            if let Err(err) = wrapped_app.terminate_tx.send(false) {
                tracing::error!(%err, "terminate failed");
            } else {
                let erased_path = state.apps_dir.join(&domain).join("erased");

                match tokio::fs::File::create(&erased_path).await {
                    Ok(mut erased_file) => {
                        let Ok(content) = UtcDateTime::now().format(LOG_FILE_FORMAT) else {
                            tracing::error!("failed to format date");
                            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                        };

                        if let Err(err) = erased_file.write_all(content.as_bytes()).await {
                            tracing::error!(%err);
                            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                        }

                        if let Err(err) = erased_file.flush().await {
                            tracing::error!(%err);
                            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                        }
                    }
                    Err(err) => {
                        tracing::error!(%err);
                        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                    }
                }

                if let Some(monitor) = &*state.monitor
                    && let Err(err) = monitor.erase(
                        domain.as_str(),
                        &wrapped_app
                            .app
                            .config
                            .cnames(Some(state.domain.as_ref()))
                            .unwrap_or_default(),
                    )
                {
                    tracing::error!(%err);
                }

                let killed_path = state.apps_dir.join(&domain).join("killed");
                let config_path = state.apps_dir.join(&domain).join(APP_CONFIG_FILENAME);

                for file in [killed_path, config_path] {
                    if file.exists()
                        && let Err(err) = tokio::fs::remove_file(&file).await
                    {
                        tracing::error!(%err);
                    }
                }

                let certs_path = state.apps_dir.join(&domain).join("certs");
                let data_path = state.apps_dir.join(&domain).join("data");
                let keys_path = state.apps_dir.join(&domain).join("keys");

                for dir in [certs_path, data_path, keys_path] {
                    if dir.exists()
                        && let Err(err) = tokio::fs::remove_dir_all(&dir).await
                    {
                        tracing::error!(%err);
                    }
                }

                tracing::info!(
                    port = wrapped_app.port,
                    version = &wrapped_app.app.config.version,
                    "erased"
                );
            }

            return StatusCode::OK.into_response();
        }

        StatusCode::NOT_FOUND.into_response()
    }
    .instrument(span)
    .await
}

// todo: OpenAPI
pub async fn accounts_list(
    State(state): State<Arc<OrdinaryHostServerState>>,
    Query(Params { domain: d }): Query<Params>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let domain = d;

    let span = tracing::info_span!("app", %domain);
    let span = span.in_scope(|| tracing::info_span!("accounts"));
    let span = span.in_scope(|| tracing::info_span!("list"));

    async {
        match crate::server::auth::check(&state, &headers, 1, &domain) {
            Ok(account) => account,
            Err(code) => return (code, Bytes::new()),
        };

        let servers = state.servers.0.read().await;

        if let Some(server) = servers.get(&0).and_then(|map| map.get(&domain))
            && let Server::App(wrapped_app) = server
        {
            match wrapped_app.app.list_accounts() {
                Ok(accounts) => return (StatusCode::OK, accounts),
                Err(err) => tracing::error!(%err, "failed to list accounts"),
            }
        }

        (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
    }
    .instrument(span)
    .await
}

// todo: OpenAPI
pub async fn invite(
    State(state): State<Arc<OrdinaryHostServerState>>,
    Query(Params { domain: d }): Query<Params>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let domain = d;

    let span = tracing::info_span!("app", %domain);
    let span = span.in_scope(|| tracing::info_span!("accounts"));
    let span = span.in_scope(|| tracing::info_span!("invite"));

    async {
        let account = match crate::server::auth::check(&state, &headers, 0, &domain) {
            Ok(account) => account,
            Err(code) => return code.into_response(),
        };

        let servers = state.servers.0.read().await;

        if let Some(server) = servers.get(&0).and_then(|map| map.get(&domain))
            && let Server::App(wrapped_app) = server
        {
            match wrapped_app.app.get_invite(&state.domain, &account, None) {
                Ok(v) => (StatusCode::OK, v).into_response(),
                Err(err) => {
                    tracing::error!(%err);
                    StatusCode::INTERNAL_SERVER_ERROR.into_response()
                }
            }
        } else {
            StatusCode::NOT_FOUND.into_response()
        }
    }
    .instrument(span)
    .await
}

pub async fn dbs(
    state: &Arc<OrdinaryHostServerState>,
    config: &OrdinaryAppConfig,
    app_path: &std::path::Path,
    app_span: Option<Span>,
) -> anyhow::Result<(Arc<OrdinaryAuth>, Arc<OrdinaryStorage>)> {
    if let Some(app_span) = app_span {
        inner_dbs(state, config, app_path)
            .instrument(app_span)
            .await
    } else {
        inner_dbs(state, config, app_path).await
    }
}

async fn inner_dbs(
    state: &Arc<OrdinaryHostServerState>,
    config: &OrdinaryAppConfig,
    app_dir: &std::path::Path,
) -> anyhow::Result<(Arc<OrdinaryAuth>, Arc<OrdinaryStorage>)> {
    let domain = config.domain(Some(state.domain.as_ref()))?;

    let data_dir = app_dir.join("data");

    fs::create_dir_all(&data_dir)?;

    let ps = page_size::get() as u64;

    let storage_size = match &config.storage_size {
        Some(s) => *s,
        None => OrdinaryAppConfig::default_storage_size().unwrap_or_default(),
    };

    // round up to full OS page
    let remainder = storage_size % ps;
    let mapsize = (storage_size - remainder) + ps;

    tracing::info!(mapsize = %bytesize::ByteSize(mapsize).display().si_short());

    let env = Arc::new(unsafe {
        let mut env_builder = EnvBuilder::new()?;
        env_builder.set_maxreaders(126)?;
        env_builder.set_mapsize(usize::try_from(mapsize)?)?;
        env_builder.set_maxdbs(14)?;
        env_builder.open(
            match data_dir.to_str() {
                Some(v) => v,
                None => bail!("data_dir not a str"),
            },
            // &(saferlmdb::open::Flags::NORDAHEAD
            //                | saferlmdb::open::Flags::WRITEMAP
            //                | saferlmdb::open::Flags::MAPASYNC),
            &saferlmdb::open::Flags::NORDAHEAD,
            0o600,
        )?
    });

    let keys_dir = app_dir.join("keys");
    fs::create_dir_all(&keys_dir)?;

    let auth_key_path = keys_dir.join("auth");

    let auth_key: [u8; 32] = if auth_key_path.exists() && auth_key_path.is_file() {
        let auth_key = fs::read(&auth_key_path)?;
        let auth_key: [u8; 32] = auth_key[..].try_into()?;
        auth_key
    } else {
        let mut auth_key = [0u8; 32];
        let mut rng = rand_chacha::ChaCha20Rng::try_from_rng(&mut SysRng)?;

        rng.fill_bytes(&mut auth_key[..]);

        let mut auth_key_file = File::create(auth_key_path)?;
        auth_key_file.write_all(&auth_key)?;
        auth_key_file.flush()?;

        auth_key
    };

    let auth = Arc::new(OrdinaryAuth::new(
        domain.clone(),
        config.auth.clone(),
        auth_key,
        env.clone(),
    )?);

    let auth_clone = auth.clone();

    let storage_key_path = keys_dir.join("storage");

    let storage_key: [u8; 32] = if storage_key_path.exists() && storage_key_path.is_file() {
        let storage_key = fs::read(&storage_key_path)?;
        let storage_key: [u8; 32] = storage_key[..].try_into()?;
        storage_key
    } else {
        let mut storage_key = [0u8; 32];
        let mut rng = rand_chacha::ChaCha20Rng::try_from_rng(&mut SysRng)?;

        rng.fill_bytes(&mut storage_key[..]);

        let mut storage_key_file = File::create(storage_key_path)?;
        storage_key_file.write_all(&storage_key)?;
        storage_key_file.flush()?;

        storage_key
    };

    let host_config = state.config.read().await;
    let storage = Arc::new(
        OrdinaryStorage::new(
            host_config.limits.storage.clone(),
            if let Some(database_config) = &config.database {
                database_config.models.clone()
            } else {
                vec![]
            },
            storage_key,
            &env,
            state.log_sizes,
            Some(app_dir.join("functions")),
            Some(state.host_dir.join("extensions")),
        )
        .await?,
    );

    let storage_clone = storage.clone();

    let mut dbs = state.dbs.lock().await;
    dbs.insert(domain.clone(), (env, auth, storage));
    Ok((auth_clone, storage_clone))
}

pub type AppMessage = (
    StartHandshake<TcpStream>,
    SocketAddr,
    u16,
    Span,
    tokio::time::Instant,
);

#[expect(clippy::too_many_arguments, clippy::too_many_lines)]
pub async fn start(
    state: &Arc<OrdinaryHostServerState>,
    config: &OrdinaryAppConfig,
    app_dir: impl AsRef<std::path::Path>,
    auth: Arc<OrdinaryAuth>,
    storage: Arc<OrdinaryStorage>,
    provision: ProvisionMode,
    cert_dir_path: PathBuf,
    shared_rt: tokio::runtime::Handle,
    app_span: Option<Span>,
) -> anyhow::Result<(
    PortsResponse,
    Arc<OrdinaryAppServer>,
    tokio::sync::watch::Sender<bool>,
    tokio::sync::watch::Receiver<bool>,
    tokio::sync::mpsc::UnboundedSender<AppMessage>,
    Option<Arc<ServerConfig>>,
    Option<Arc<ServerConfig>>,
)> {
    let host = state.domain.clone();
    let domain = config.domain(Some(host.as_ref()))?;
    let preferred_port = if state.secure {
        config.https_port(Some(host.as_ref()))
    } else {
        config.http_port(Some(host.as_ref()))
    };

    let (acme_state, acme_config, server_config) = get_acme_and_rustls_components(
        state,
        config,
        &storage,
        &provision,
        &cert_dir_path,
        &host,
        &domain,
    )?;

    let host_config = state.config.read().await;

    let app = match OrdinaryAppServer::new(
        config.clone(),
        &Arc::new(host_config.clone()),
        app_dir,
        auth,
        storage,
        state.secure,
        state.secure_cookies,
        state.log_headers,
        state.log_ips,
        Some(state.server_span.clone()),
        app_span.clone(),
        host_config.domain().map(ToString::to_string),
    )
    .await
    {
        Ok(app) => Arc::new(app),
        Err(err) => {
            tracing::error!(%err, "failed to create app");
            bail!("failed to create app");
        }
    };

    let (stream_tx, mut stream_rx) = tokio::sync::mpsc::unbounded_channel::<AppMessage>();

    let app_clone = app.clone();

    let (tx, rx) = oneshot::channel::<PortsResponse>();
    let (terminate_tx, terminate_rx) = tokio::sync::watch::channel(true);

    let server_span = state.server_span.clone();

    let cnames_list = app_clone
        .config
        .cnames(Some(state.domain.as_ref()))
        .unwrap_or_default();

    let proxies_list = app_clone
        .config
        .http
        .as_ref()
        .and_then(|http_config| {
            http_config.proxies.as_ref().map(|proxies| {
                proxies
                    .iter()
                    .filter_map(|p| p.domain.clone())
                    .collect::<Vec<_>>()
            })
        })
        .unwrap_or_default();

    let domain_clone = domain.clone();
    let provision_clone = provision.clone();

    let dedicated_port = state.dedicated_ports;

    let mode = if state.secure {
        SecurityMode::Secure(cert_dir_path, provision)
    } else {
        SecurityMode::Insecure
    };

    let (signal_tx_option, close_rx_option) = {
        let signal_tx_read = state.signal_tx.read();
        let close_rx_read = state.close_rx.read();

        (signal_tx_read.clone(), close_rx_read.clone())
    };

    let terminate_rx_clone = terminate_rx.clone();
    let app_span_clone = app_span.clone();
    let acme_config_clone = acme_config.clone();
    let server_config_clone = server_config.clone();

    let app_fut = async move {
        let domain = domain_clone;
        let domain_clone = domain.clone();
        let domain_clone2 = domain.clone();

        let acme_span = server_span.in_scope(|| {
                    #[cfg(tracing_unstable)]
                    let cnames = tracing::field::valuable(&cnames_list);
                    #[cfg(not(tracing_unstable))]
                    let cnames = tracing::field::debug(&cnames_list);

                    #[cfg(tracing_unstable)]
                    let proxies_list = tracing::field::valuable(&proxies_list);
                    #[cfg(not(tracing_unstable))]
                    let proxies_list = tracing::field::debug(&proxies_list);

                    tracing::info_span!("acme", domain = %domain_clone, cnames, proxies = proxies_list, provision = %provision_clone)
                });

        if let Some(state) = acme_state
            && let Some(signal_tx) = &signal_tx_option
        {
            ordinary_server_utils::acme_task(
                acme_span.clone(),
                state,
                signal_tx.clone(),
                Some(terminate_rx_clone.clone()),
            );
        }

        let channel_app = app_clone.clone();

        let acme_config_clone = acme_config_clone.clone();
        let server_config_clone = server_config_clone.clone();
        let acme_config_clone2 = acme_config_clone.clone();
        let server_config_clone2 = server_config_clone.clone();

        let app_span_clone2 = app_span_clone.clone();

        let mut terminate_rx_clone2 = terminate_rx_clone.clone();
        let mut terminate_rx_clone = terminate_rx_clone.clone();

        let channel_fut = async move {
            let Some(signal_tx) = &signal_tx_option else {
                bail!("no signal tx");
            };
            let Some(close_rx) = &close_rx_option else {
                bail!("no close rx");
            };

            if let Some(default_rustls_config) = &server_config_clone2 {
                while let Some((start_handshake, remote_addr, local_port, conn_span, deadline)) = tokio::select! {
                    message = stream_rx.recv() => {
                        message
                    }
                    () = signal_tx.closed() => {
                        if let Some(span) = &app_span_clone2 {
                            span.in_scope(|| {
                              tracing::warn!("handshake channel closed");
                            });
                        } else {
                            tracing::warn!(domain = %domain_clone2, "handshake channel closed");
                        }
                        None
                    }
                    _ = terminate_rx_clone2.changed() => {
                        if let Some(span) = &app_span_clone2 {
                            span.in_scope(|| {
                              tracing::warn!("handshake channel closed");
                            });
                        } else {
                            tracing::warn!(domain = %domain_clone2, "handshake channel closed");
                        }
                        None
                    }
                } {
                    let signal_tx = signal_tx.clone();
                    let close_rx = close_rx.clone();

                    let app_service = (*channel_app.app_service).clone();
                    let challenge_rustls_config = acme_config_clone2.clone();
                    let default_rustls_config = default_rustls_config.clone();

                    let conn_span = conn_span.clone();
                    let mut terminate_rx_clone = terminate_rx_clone2.clone();

                    let conn_span_clone = conn_span.clone();

                    tokio::spawn(async move {
                        handle_tls_handshake(
                            local_port,
                            conn_span_clone,
                            start_handshake,
                            ConnectionKind::Http(app_service),
                            remote_addr,
                            challenge_rustls_config,
                            default_rustls_config,
                            &signal_tx,
                            &close_rx,
                            Some(&mut terminate_rx_clone),
                            deadline,
                        )
                        .instrument(conn_span)
                        .await;
                    });
                }
            } else {
                while let Some((_start_handshake, _addr, _port, _conn_span, _deadline)) = tokio::select! {
                    message = stream_rx.recv() => {
                        message
                    }
                    () = signal_tx.closed() => {
                        if let Some(span) = &app_span_clone2 {
                            span.in_scope(|| {
                              tracing::warn!("handshake channel closed");
                            });
                        } else {
                            tracing::warn!(domain = %domain_clone2, "handshake channel closed");
                        }
                        None
                    }
                    _ = terminate_rx_clone2.changed() => {
                        if let Some(span) = &app_span_clone2 {
                            span.in_scope(|| {
                              tracing::warn!("handshake channel closed");
                            });
                        } else {
                            tracing::warn!(domain = %domain_clone2, "handshake channel closed");
                        }
                        None
                    }
                } {
                    // todo: handle for insecure (will need to handle non TLS streams)
                }
            }

            drop(signal_tx_option);
            drop(close_rx_option);

            Ok(())
        };

        let res = if dedicated_port {
            let listener = {
                if let Some(preferred_port) = preferred_port {
                    if let Ok(listener) =
                        TcpListener::bind((Ipv6Addr::UNSPECIFIED, preferred_port)).await
                    {
                        listener
                    } else {
                        if let Some(span) = &app_span_clone {
                            span.in_scope(|| {
                                tracing::warn!(port = preferred_port, "failed to assign preferred");
                            });
                        } else {
                            tracing::warn!(port = preferred_port, "failed to assign preferred");
                        }

                        let Ok(listener) = TcpListener::bind((Ipv6Addr::UNSPECIFIED, 0)).await
                        else {
                            if let Some(span) = &app_span_clone {
                                span.in_scope(|| {
                                    tracing::error!("failed to assign port");
                                });
                            } else {
                                tracing::error!("failed to assign port");
                            }
                            return;
                        };

                        listener
                    }
                } else {
                    let Ok(listener) = TcpListener::bind((Ipv6Addr::UNSPECIFIED, 0)).await else {
                        if let Some(span) = &app_span_clone {
                            span.in_scope(|| {
                                tracing::error!("failed to assign port");
                            });
                        } else {
                            tracing::error!("failed to assign port");
                        }
                        return;
                    };

                    listener
                }
            };

            let mut proxy_listeners: ProxyListeners = FxHashMap::default();
            let mut proxy_ports: BTreeMap<String, Vec<u16>> = BTreeMap::new();

            for (preferred_port, map) in &app_clone.servers.0 {
                for (domain, router) in map {
                    let ordinary_app::server::Server::HttpProxy(_router) = router else {
                        continue;
                    };

                    let listener = if *preferred_port != 0 {
                        if let Ok(listener) =
                            TcpListener::bind((Ipv6Addr::UNSPECIFIED, *preferred_port)).await
                        {
                            listener
                        } else {
                            if let Some(span) = &app_span_clone {
                                span.in_scope(|| {
                                    tracing::warn!(
                                        port = preferred_port,
                                        "failed to assign preferred"
                                    );
                                });
                            } else {
                                tracing::warn!(port = preferred_port, "failed to assign preferred");
                            }

                            let Ok(listener) = TcpListener::bind((Ipv6Addr::UNSPECIFIED, 0)).await
                            else {
                                if let Some(span) = &app_span_clone {
                                    span.in_scope(|| {
                                        tracing::error!("failed to assign port");
                                    });
                                } else {
                                    tracing::error!("failed to assign port");
                                }
                                return;
                            };

                            listener
                        }
                    } else {
                        let Ok(listener) = TcpListener::bind((Ipv6Addr::UNSPECIFIED, 0)).await
                        else {
                            if let Some(span) = &app_span_clone {
                                span.in_scope(|| {
                                    tracing::error!("failed to assign port");
                                });
                            } else {
                                tracing::error!("failed to assign port");
                            }
                            return;
                        };

                        listener
                    };

                    let proxy_port = listener
                        .local_addr()
                        .expect("no local addr for listener")
                        .port();

                    if let Some(map) = proxy_listeners.get_mut(&proxy_port) {
                        map.insert(domain.clone(), listener);
                    } else {
                        let mut map = HashMap::new();
                        map.insert(domain.clone(), listener);

                        proxy_listeners.insert(proxy_port, map);
                    }

                    if let Some(list) = proxy_ports.get_mut(&**domain) {
                        list.push(proxy_port);
                    } else {
                        proxy_ports.insert(domain.clone(), vec![proxy_port]);
                    }
                }
            }

            let app_port = listener
                .local_addr()
                .expect("no local addr for listener")
                .port();

            if let Some(span) = &app_span_clone {
                span.in_scope(|| {
                    tracing::info!("running");
                });
            } else {
                tracing::info!(%domain, "running");
            }

            if let Err(err) = tx.send(PortsResponse {
                app: Some(app_port),
                proxies: Some(proxy_ports),
            }) {
                if let Some(span) = &app_span_clone {
                    span.in_scope(|| {
                        tracing::error!(%err);
                    });
                } else {
                    tracing::error!(%domain, %err);
                }
            }

            let socket_fut = app_clone.start(
                Some(host.as_ref()),
                listener,
                None,
                Some(proxy_listeners),
                mode,
                acme_config_clone,
                server_config_clone,
                shutdown_signal,
                true,
            );

            tokio::select! {
                channel = channel_fut => channel,
                socket = socket_fut => socket,
                _ = terminate_rx_clone.changed() => Ok(()),
            }
        } else {
            if let Err(err) = tx.send(PortsResponse {
                app: None,
                proxies: None,
            }) {
                if let Some(span) = &app_span_clone {
                    span.in_scope(|| {
                        tracing::error!(%err);
                    });
                } else {
                    tracing::error!(%domain, %err);
                }
            }

            tokio::select! {
                channel = channel_fut => channel,
                _ = terminate_rx_clone.changed() => Ok(()),
            }
        };

        match res {
            Ok(()) => {
                if let Some(span) = app_span_clone {
                    span.in_scope(|| tracing::info!("stopped"));
                } else {
                    tracing::info!(%domain, "stopped");
                }
            }
            Err(err) => {
                if let Some(span) = app_span_clone {
                    span.in_scope(|| tracing::error!(%err));
                } else {
                    tracing::error!(%domain, %err);
                }
            }
        }
    };

    if let Some(runtime) = &config.runtime {
        match runtime {
            RuntimeMode::Shared => {
                std::thread::spawn(move || {
                    if let Some(app_span) = app_span {
                        app_span.in_scope(|| {
                            tracing::info!(runtime = %"shared", "spawning");
                        });
                    } else {
                        tracing::info!(%domain, runtime = %"shared", "spawning");
                    }

                    shared_rt.block_on(app_fut);
                });
            }
            RuntimeMode::SingleThreaded => {
                std::thread::spawn(move || {
                    if let Some(app_span) = app_span.clone() {
                        app_span.in_scope(|| {
                            tracing::info!(runtime = %"single-threaded", "spawning");
                        });
                    } else {
                        tracing::info!(%domain, runtime = %"single-threaded", "spawning");
                    }

                    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                    else {
                        if let Some(app_span) = app_span.clone() {
                            app_span.in_scope(|| {
                                tracing::error!("failed to start runtime");
                            });
                        } else {
                            tracing::error!(%domain, "failed to start runtime");
                        }
                        return;
                    };

                    rt.block_on(app_fut);
                });
            }
            RuntimeMode::MultiThreaded => {
                std::thread::spawn(move || {
                    if let Some(app_span) = app_span.clone() {
                        app_span.in_scope(|| {
                            tracing::info!(runtime = %"multi-threaded", "spawning");
                        });
                    } else {
                        tracing::info!(%domain, runtime = %"multi-threaded", "spawning");
                    }

                    let Ok(rt) = tokio::runtime::Runtime::new() else {
                        if let Some(app_span) = app_span {
                            app_span.in_scope(|| {
                                tracing::error!("failed to start runtime");
                            });
                        } else {
                            tracing::error!(%domain, "failed to start runtime");
                        }

                        return;
                    };

                    rt.block_on(app_fut);
                });
            }
        }
    } else {
        std::thread::spawn(move || {
            if let Some(app_span) = app_span {
                app_span.in_scope(|| {
                    tracing::info!(runtime = %"shared", "spawning");
                });
            } else {
                tracing::info!(domain, runtime = %"shared", "spawning");
            }

            shared_rt.block_on(app_fut);
        });
    }

    match rx.recv() {
        Ok(ports_res) => {
            return Ok((
                ports_res,
                app,
                terminate_tx,
                terminate_rx,
                stream_tx,
                acme_config,
                server_config,
            ));
        }
        Err(err) => tracing::error!(?err, "failed to receive port"),
    }

    bail!("failed at some point")
}

#[expect(clippy::type_complexity)]
fn get_acme_and_rustls_components(
    state: &Arc<OrdinaryHostServerState>,
    config: &OrdinaryAppConfig,
    storage: &Arc<OrdinaryStorage>,
    provision: &ProvisionMode,
    cert_dir_path: &std::path::Path,
    host: &str,
    domain: &str,
) -> anyhow::Result<(
    Option<AcmeState<Error>>,
    Option<Arc<ServerConfig>>,
    Option<Arc<ServerConfig>>,
)> {
    let res = match provision {
        ProvisionMode::SelfSigned => {
            let cert_dir_path = state.apps_dir.join(domain).join("certs");

            ordinary_server_utils::generate_self_signed_loopback_certs(&cert_dir_path)?;

            let rustls_config = rustls_server_config_from_paths(
                cert_dir_path.join("key.pem"),
                cert_dir_path.join("crt.pem"),
            )?;

            (None, None, Some(rustls_config))
        }
        ProvisionMode::Custom => {
            let rustls_config =
                if let Some((key_name, cert_name)) = config.app_tls_from_secrets(Some(host)) {
                    let Some(key_secret) = storage.secrets.get(&key_name)? else {
                        bail!("key_secret not found");
                    };
                    let Some(cert_secret) = storage.secrets.get(&cert_name)? else {
                        bail!("cert_secret not found");
                    };

                    Some(rustls_server_config_from_bytes(
                        key_secret.as_ref(),
                        cert_secret.as_ref(),
                    )?)
                } else if let Some((key_path, cert_path)) = config.app_tls_from_fs(Some(host)) {
                    Some(rustls_server_config_from_paths(key_path, cert_path)?)
                } else {
                    None
                };

            (None, None, rustls_config)
        }
        ProvisionMode::LetsEncryptStaging | ProvisionMode::LetsEncryptProduction => {
            let Some(contacts) = &config.contacts else {
                bail!("contacts cannot be unset");
            };

            let contacts = contacts
                .iter()
                .map(|c| format!("mailto:{c}"))
                .collect::<Vec<String>>();

            let mut domains = vec![domain.to_string()];

            if let Some(cnames) = config.cnames(Some(state.domain.as_ref())) {
                for cname in cnames {
                    domains.push(cname);
                }
            }

            if let Some(http_config) = &config.http
                && let Some(proxies) = &http_config.proxies
            {
                for proxy in proxies {
                    if let Some(custom_domain) = &proxy.domain {
                        domains.push(custom_domain.clone());
                    }
                }
            }

            let (acme_state, challenge_rustls_config, default_rustls_config) =
                build_lets_encrypt_tls(cert_dir_path, provision, &domains, contacts)?;

            (
                Some(acme_state),
                Some(challenge_rustls_config),
                Some(default_rustls_config),
            )
        }
    };

    Ok(res)
}
