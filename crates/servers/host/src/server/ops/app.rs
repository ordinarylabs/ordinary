// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use axum::Json;
use ordinary_app::server::OrdinaryAppServer;
use ordinary_auth::OrdinaryAuth;
use ordinary_config::{APP_CONFIG_FILENAME, OrdinaryAppConfig};
use ordinary_storage::OrdinaryStorage;
use ordinary_storage::saferlmdb::{self, EnvBuilder};
use rand_chacha::rand_core::{Rng, SeedableRng};
use serde::Deserialize;
use std::collections::BTreeMap;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use tracing::{Instrument, Span};

use crate::PortsResponse;
use crate::server::apps::copy_app_servers_to_host_servers;
use crate::server::openapi::{APP, HOST, ROOT};
use crate::server::ops::{
    LogFilesParams, LogMetadataParams, log_files_helper, log_files_metadata_helper,
};
use crate::server::{OrdinaryHostServerState, Server};
use anyhow::bail;
use getrandom::SysRng;
use ordinary_app::server::start::{Listener, TcpListeners};
use ordinary_monitor::{LOG_FILE_FORMAT, LogFileMetadata, LogLine};
use ordinary_server_utils::SecurityMode;
use ordinary_server_utils::shutdown_signal;
use rustc_hash::FxHashMap;
use std::fs;
use std::fs::File;
use std::io::Write;
use std::net::Ipv6Addr;
use std::path::PathBuf;
use std::sync::Arc;
use time::UtcDateTime;
use utoipa::IntoParams;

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

#[utoipa::path(
    put,
    path = "/app/deploy",
    tag = APP,
    request_body(content = OrdinaryAppConfig, content_type = "application/json"),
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

    let Ok(_shared_rt) = tokio::runtime::Handle::try_current() else {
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

        let servers = state.servers.0.read().await;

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
            app_path.join("certs"),
            Some(
                state
                    .server_span
                    .clone()
                    .in_scope(|| tracing::info_span!("app", domain = %domain)),
            ),
        )
        .await
        {
            Ok((ports_res, app, terminate_tx, terminate_rx)) => {
                if let Some(server) = servers.get(&0).and_then(|s| s.get(&domain))
                    && let Server::App(wrapped_app) = server
                {
                    if let Err(err) = wrapped_app.terminate_tx.send(false) {
                        tracing::error!(%err, "terminate failed");
                    } else {
                        tracing::info!(version = &wrapped_app.app.config.version, "killed");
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

                copy_app_servers_to_host_servers(
                    &state.servers,
                    &app,
                    &terminate_tx,
                    &terminate_rx,
                )
                .await;

                #[cfg(tracing_unstable)]
                let ports = ports_res
                    .ports
                    .as_ref()
                    .map(|p| tracing::field::valuable(p));
                #[cfg(not(tracing_unstable))]
                let ports = ports_res.ports.as_ref().map(|p| tracing::field::debug(p));

                tracing::info!(ports, "restarted");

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
}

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
    Query(RestartParams { domain }): Query<RestartParams>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let span = tracing::info_span!("app", %domain);
    let span = span.in_scope(|| tracing::info_span!("restart"));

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

            let servers = state.servers.0.read().await;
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
                    state.apps_dir.join(&domain).join("certs"),
                    Some(
                        state
                            .server_span
                            .clone()
                            .in_scope(|| tracing::info_span!("app", domain = %domain)),
                    ),
                )
                .await
                {
                    Ok((ports_res, app, terminate_tx, terminate_rx)) => {
                        if let Some(server) = servers.get(&0).and_then(|map| map.get(&domain))
                            && let Server::App(wrapped_app) = server
                        {
                            if let Err(err) = wrapped_app.terminate_tx.send(false) {
                                tracing::error!(%err, "terminate failed");
                            } else {
                                tracing::info!(version = &wrapped_app.app.config.version, "killed");
                            }
                        }

                        copy_app_servers_to_host_servers(
                            &state.servers,
                            &app,
                            &terminate_tx,
                            &terminate_rx,
                        )
                        .await;

                        #[cfg(tracing_unstable)]
                        let ports = ports_res
                            .ports
                            .as_ref()
                            .map(|p| tracing::field::valuable(p));
                        #[cfg(not(tracing_unstable))]
                        let ports = ports_res.ports.as_ref().map(|p| tracing::field::debug(p));

                        tracing::info!(ports, "restarted");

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
    Query(Params { domain }): Query<Params>,
    headers: HeaderMap,
) -> impl IntoResponse {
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

                tracing::info!(version = &wrapped_app.app.config.version, "erased");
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
    Query(Params { domain }): Query<Params>,
    headers: HeaderMap,
) -> impl IntoResponse {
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
    Query(Params { domain }): Query<Params>,
    headers: HeaderMap,
) -> impl IntoResponse {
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

#[expect(clippy::too_many_lines)]
pub async fn start(
    state: &Arc<OrdinaryHostServerState>,
    config: &OrdinaryAppConfig,
    app_dir: impl AsRef<std::path::Path>,
    auth: Arc<OrdinaryAuth>,
    storage: Arc<OrdinaryStorage>,
    cert_dir_path: PathBuf,
    app_span: Option<Span>,
) -> anyhow::Result<(
    PortsResponse,
    Arc<OrdinaryAppServer>,
    tokio::sync::watch::Sender<bool>,
    tokio::sync::watch::Receiver<bool>,
)> {
    let host = state.domain.clone();
    let host_config = state.config.read().await;

    let (override_http_port, override_https_port) = if state.dedicated_ports {
        (None, None)
    } else {
        (Some(state.http_port), Some(state.https_port))
    };

    let (app, acme_states) = OrdinaryAppServer::new(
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
        override_https_port,
        override_http_port,
        cert_dir_path,
    )
    .await?;

    let app = Arc::new(app);
    let app_clone = app.clone();

    let (terminate_tx, terminate_rx) = tokio::sync::watch::channel(true);

    let server_span = state.server_span.clone();

    let dedicated_ports = state.dedicated_ports;

    let mode = if state.secure {
        SecurityMode::Secure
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

    if let Some(signal_tx) = &signal_tx_option
        && let Some(close_rx) = &close_rx_option
    {
        for (acme_state, domains) in acme_states.into_iter().flatten() {
            ordinary_server_utils::acme_task(
                &server_span,
                &domains,
                acme_state,
                signal_tx,
                close_rx,
                Some(terminate_rx_clone.clone()),
            );
        }
    }

    let mut terminate_rx_clone = terminate_rx_clone.clone();
    let mut ports_res = PortsResponse { ports: None };

    if dedicated_ports {
        let mut listeners: TcpListeners = FxHashMap::default();
        let mut domain_ports: BTreeMap<String, Vec<u16>> = BTreeMap::new();

        for (preferred_port, servers) in app_clone.servers.list() {
            let listener = if *preferred_port != 0 {
                if let Ok(listener) =
                    TcpListener::bind((Ipv6Addr::UNSPECIFIED, *preferred_port)).await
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

                    let Ok(listener) = TcpListener::bind((Ipv6Addr::UNSPECIFIED, 0)).await else {
                        bail!("failed to assign port");
                    };

                    listener
                }
            } else {
                let Ok(listener) = TcpListener::bind((Ipv6Addr::UNSPECIFIED, 0)).await else {
                    bail!("failed to assign port");
                };

                listener
            };

            let port = listener
                .local_addr()
                .expect("no local addr for listener")
                .port();

            listeners.entry(port).or_insert_with(|| Listener {
                listener,
                domains: vec![],
                is_http: servers.iter().last().is_some_and(|(_, server)| !{
                    matches!(server, ordinary_app::server::Server::TcpProxy { .. })
                }),
            });

            for (domain, _server) in servers {
                if let Some(listener) = listeners.get_mut(&port) {
                    listener.domains.push(domain.clone());
                }

                if let Some(list) = domain_ports.get_mut(&**domain) {
                    list.push(port);
                } else {
                    domain_ports.insert(domain.clone(), vec![port]);
                }
            }
        }

        ports_res.ports = Some(domain_ports);

        tokio::spawn(async move {
            let app_fut = app_clone.start(
                Some(host.as_ref()),
                listeners,
                None,
                mode,
                shutdown_signal,
                Some(terminate_rx_clone.clone()),
                true,
                vec![],
            );

            if let Err(err) = tokio::select! {
                app = app_fut => app,
                _ = terminate_rx_clone.changed() => Ok(()),
            } {
                tracing::error!(%err);
            }
        });
    }

    Ok((ports_res, app, terminate_tx, terminate_rx))
}
