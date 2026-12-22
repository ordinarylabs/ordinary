// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::auth::AccountLockManager;
use crate::server::openapi::ApiDoc;
use crate::server::{OrdinaryHostServer, OrdinaryHostServerState, ops};
use aes_gcm::aead::rand_core::UnwrapErr;
use axum::Router;
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::{delete, get, post, put};
use getrandom::SysRng;
use hashbrown::{HashMap, HashSet};
use ordinary_auth::oidc::reqwest::header::{
    CONTENT_SECURITY_POLICY, CONTENT_TYPE, HeaderMap, HeaderValue,
};
use ordinary_auth::oidc::reqwest::{StatusCode, header};
use ordinary_config::{
    DEFAULT_ALT_HTTP_PORT, DEFAULT_ALT_HTTPS_PORT, STANDARD_HTTP_PORT, STANDARD_HTTPS_PORT,
};
use ordinary_server_utils::metrics::setup_metrics;
use ordinary_server_utils::middleware::{ServiceKind, apply_common_middleware};
use ordinary_server_utils::{
    GMT_FORMAT, REPORTING_ENDPOINTS, SecurityMode, WrappedRedactedHashingAlg,
    get_no_decompression_reqwest_client, reports,
};
use parking_lot::RwLock;
use std::future::ready;
use std::process;
use std::sync::Arc;
use std::time::Duration;
use time::UtcDateTime;
use tokio::sync::watch::Sender;
use tower::ServiceBuilder;
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::timeout::TimeoutLayer;
use tracing::Span;
use utoipa::OpenApi;
use utoipa_swagger_ui::{Config, SwaggerUi};
use x25519_dalek::{PublicKey, StaticSecret};

#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    clippy::fn_params_excessive_bools
)]
#[inline]
pub async fn host_service(
    server: &OrdinaryHostServer,
    signal_tx: &Sender<()>,
    server_span: Span,
    mode: &SecurityMode,
    secure_cookies: bool,
    log_headers: bool,
    log_ips: bool,
    log_sizes: bool,
    dedicated_ports: bool,
    stored_logs: bool,
    redacted_hash: Arc<Option<WrappedRedactedHashingAlg>>,
    openapi: bool,
    swagger: bool,
    danger_dns_no_verify: bool,
    https_port: u16,
    http_port: u16,
) -> anyhow::Result<(Arc<OrdinaryHostServerState>, Router)> {
    let pid = process::id();

    let start_span = tracing::info_span!(
        "start",
        pid,
        domain = %server.config.domain
    );

    let server_span_clone = server_span.clone();

    let host_domain_clone = server.config.domain.clone();
    let host_domain_clone2 = server.config.domain.clone();

    let limits = simd_json::to_string(&server.config.limits)?;
    let extensions = simd_json::to_string(&server.config.extensions)?;

    let account_lock_manager = Arc::new(AccountLockManager::new(&server.env)?);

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
            dedicated_ports,
            http_port,
            https_port,
            server_span: server_span.clone(),
            monitor: server.monitor.clone(),
            metrics: Arc::new(setup_metrics(&server_span_clone, signal_tx.clone())?),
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

            account_lock_manager,

            danger_dns_no_verify,

            reqwest_client,
            oidc_http_client,
            oidc_redirect_url,
            oidc_loopback_redirect_url,

            dh_keypair: (static_secret, public_key),
        }))
    })?;

    let port = if secure { https_port } else { http_port };

    let reports_endpoint = if port == STANDARD_HTTP_PORT || port == STANDARD_HTTPS_PORT {
        format!(
            "http{}://{}/reports",
            if state.secure { "s" } else { "" },
            server.config.domain
        )
    } else {
        format!(
            "http{}://{}:{port}/reports",
            if state.secure { "s" } else { "" },
            server.config.domain
        )
    };

    let reporting_endpoints =
        format!("csp=\"{reports_endpoint}/csp\", coep=\"{reports_endpoint}/coep\"");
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
            get(|| {
                ready((
                    StatusCode::OK,
                    [(CONTENT_TYPE, mime::APPLICATION_JSON.as_ref())],
                    api,
                ))
            })
            .route_layer(ordinaryd_resource_layers.clone()),
        );
    }

    if server.config.console {
        let config = state.config.read().await;

        let mut console_router = super::web::setup_routes(
            &config.domain,
            if state.secure {
                config.https_port.unwrap_or(STANDARD_HTTPS_PORT)
            } else {
                config.http_port.unwrap_or(STANDARD_HTTP_PORT)
            },
            swagger,
            config.invite_token_link.as_deref().unwrap_or("/"),
            state.secure,
            config.oidc.clone().unwrap_or_default(),
        )?;
        console_router = console_router.route_layer(ordinaryd_resource_layers.clone());
        service = service.merge(console_router);
    }

    tracing::debug!("setting up CSP reports");
    let reports_router = reports::setup_routes("/reports");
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
        .route(
            "/v1/accounts/access/cookies",
            get(ops::accounts::access_cookies),
        )
        .route("/v1/accounts/logout", post(ops::accounts::logout))
        .route(
            "/v1/accounts/logout/cookies",
            post(ops::accounts::logout_cookies),
        )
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
        .route("/v1/app/config", get(ops::app::config))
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
        .route("/v1/app/assets/metadata", get(ops::assets::metadata))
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
        .fallback(|| async { (StatusCode::NOT_FOUND, "not found") });

    tracing::debug!("applying common middleware");
    let mut service = apply_common_middleware(
        service,
        &state.clone(),
        Some(&server_span_clone),
        Some(host_domain_clone.clone()),
        log_headers,
        log_ips,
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
    Ok((state, service))
}
