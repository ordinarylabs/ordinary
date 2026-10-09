// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use askama::Template;
use axum::Router;
use axum::extract::Query;
use axum::http::header::{CONTENT_SECURITY_POLICY, CONTENT_TYPE};
use axum::http::{StatusCode, Uri};
use axum::response::IntoResponse;
use axum::routing::get;
use ordinary_builtins::{
    HOST_CLIENT_JS, HOST_FAVICON, HOST_INDEX_HTML_CSP, HOST_INDEX_HTML_INSECURE_CSP,
    HOST_LOGIN_HTML_CSP, HOST_LOGIN_HTML_INSECURE_CSP, HOST_REGISTER_HTML_CSP,
    HOST_REGISTER_HTML_INSECURE_CSP, HOST_STYLES_CSS, HostIndexHtml, HostLoginHtml,
    HostRegisterHtml, V1_WASM,
};
use ordinary_server_utils::SERVER;
use serde::Deserialize;
use std::future::ready;
use std::str::FromStr;
use utoipa::IntoParams;

#[derive(Deserialize, IntoParams)]
struct ExternalClientParams {
    redirect: Option<String>,
}

#[allow(clippy::too_many_lines)]
pub fn setup_routes<S>(
    domain: &str,
    swagger: bool,
    invite_token_link: &str,
    secure: bool,
) -> anyhow::Result<Router<S>>
where
    S: Clone + Send + Sync + 'static,
{
    tracing::debug!("setting up index.html template");
    let index_html_template = HostIndexHtml {
        domain,
        server: SERVER,
        swagger,
    };
    let index_html = index_html_template.render()?;

    tracing::debug!("setting up login.html template");
    let login_html_template = HostLoginHtml { domain, swagger };
    let login_html = login_html_template.render()?;

    tracing::debug!("setting up register.html template");
    let register_html_template = HostRegisterHtml {
        domain,
        swagger,
        invite_token_link,
    };
    let register_html = register_html_template.render()?;

    let router = Router::new()
        .route(
            "/favicon.svg",
            get(|| {
                ready((
                    StatusCode::OK,
                    [(CONTENT_TYPE, "image/svg+xml")],
                    HOST_FAVICON,
                ))
            }),
        )
        .route(
            "/client.wasm",
            get(|| {
                ready((
                    StatusCode::OK,
                    [(CONTENT_TYPE, "application/wasm")],
                    V1_WASM,
                ))
            }),
        )
        .route(
            "/client.js",
            get(|| {
                ready((
                    StatusCode::OK,
                    [(CONTENT_TYPE, "text/javascript")],
                    HOST_CLIENT_JS,
                ))
            }),
        )
        .route(
            "/styles.css",
            get(|| {
                ready((
                    StatusCode::OK,
                    [(CONTENT_TYPE, "text/css")],
                    HOST_STYLES_CSS,
                ))
            }),
        )
        .route(
            "/",
            get(move || {
                ready((
                    StatusCode::OK,
                    [
                        (CONTENT_TYPE, "text/html"),
                        (
                            CONTENT_SECURITY_POLICY,
                            if secure {
                                HOST_INDEX_HTML_CSP
                            } else {
                                HOST_INDEX_HTML_INSECURE_CSP
                            },
                        ),
                    ],
                    index_html.clone(),
                ))
            }),
        )
        .route(
            "/login",
            get(async move |Query(params): Query<ExternalClientParams>| {
                let mut csp = if secure {
                    HOST_LOGIN_HTML_CSP
                } else {
                    HOST_LOGIN_HTML_INSECURE_CSP
                }
                .to_string();

                if let Some(redirect) = params.redirect
                    && let Ok(parsed) = Uri::from_str(redirect.as_str())
                    && let Some(host) = parsed.host()
                    // todo: allow for additional applications to be approved
                    && host == "127.0.0.1"
                {
                    csp = csp.replace(
                        " report-to csp",
                        &format!(" connect-src 'self' {redirect}; report-to csp"),
                    );
                }

                (
                    StatusCode::OK,
                    [
                        (CONTENT_TYPE, "text/html"),
                        (CONTENT_SECURITY_POLICY, csp.as_str()),
                    ],
                    login_html.clone(),
                )
                    .into_response()
            }),
        )
        .route(
            "/register",
            get(async move |Query(params): Query<ExternalClientParams>| {
                let mut csp = if secure {
                    HOST_REGISTER_HTML_CSP
                } else {
                    HOST_REGISTER_HTML_INSECURE_CSP
                }
                .to_string();

                if let Some(redirect) = params.redirect
                    && let Ok(parsed) = Uri::from_str(redirect.as_str())
                    && let Some(host) = parsed.host()
                    // todo: allow for additional applications to be approved
                    && host == "127.0.0.1"
                {
                    csp = csp.replace(
                        " report-to csp",
                        &format!(" connect-src 'self' {redirect}; report-to csp"),
                    );
                }

                (
                    StatusCode::OK,
                    [
                        (CONTENT_TYPE, "text/html"),
                        (CONTENT_SECURITY_POLICY, csp.as_str()),
                    ],
                    register_html.clone(),
                )
                    .into_response()
            }),
        );

    Ok(router)
}
