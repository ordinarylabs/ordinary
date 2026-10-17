// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use askama::Template;
use axum::Router;
use axum::extract::Query;
use axum::http::header::{CONTENT_SECURITY_POLICY, CONTENT_TYPE};
use axum::http::{Response, StatusCode, Uri};
use axum::response::IntoResponse;
use axum::routing::get;
use ordinary_builtins::{
    HOST_AUTH_JS, HOST_FAVICON, HOST_INDEX_HTML_CSP, HOST_INDEX_HTML_INSECURE_CSP,
    HOST_LOGIN_HTML_CSP, HOST_LOGIN_HTML_INSECURE_CSP, HOST_OIDC_HTML_CSP,
    HOST_OIDC_HTML_INSECURE_CSP, HOST_REGISTER_HTML_CSP, HOST_REGISTER_HTML_INSECURE_CSP,
    HOST_STYLES_CSS, HostEventsJs, HostIndexHtml, HostLoginHtml, HostOidcHtml, HostRegisterHtml,
    V1_WASM,
};
use ordinary_config::OidcProvider;
use ordinary_server_utils::{Fail, SERVER, events};
use serde::Deserialize;
use std::future::ready;
use std::str::FromStr;
use utoipa::IntoParams;

#[derive(Deserialize, IntoParams)]
struct ExternalClientParams {
    redirect: Option<String>,
}

impl ExternalClientParams {
    #[expect(clippy::unnecessary_wraps)]
    fn integrity_check(&self, csp: &mut String) -> Result<(), Fail> {
        // todo: implement server-side integrity check

        if let Some(redirect) = &self.redirect
            && let Ok(parsed) = Uri::from_str(redirect.as_str())
            && let Some(host) = parsed.host()
            // todo: allow for additional applications to be approved
            && host == "127.0.0.1"
        {
            *csp = csp.replace(
                " report-to csp",
                &format!(" connect-src 'self' {redirect}; report-to csp"),
            );
        }

        Ok(())
    }
}

#[expect(clippy::too_many_lines)]
pub fn setup_routes<S>(
    domain: &str,
    swagger: bool,
    invite_token_link: &str,
    secure: bool,
    oidc_providers: Vec<OidcProvider>,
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

    tracing::debug!("setting up register.html template");
    let register_html_template = HostRegisterHtml {
        domain,
        swagger,
        oidc_providers: oidc_providers.clone(),
        invite_token_link,
    };
    let register_html = register_html_template.render()?;

    tracing::debug!("setting up login.html template");
    let login_html_template = HostLoginHtml {
        domain,
        swagger,
        oidc_providers,
    };
    let login_html = login_html_template.render()?;

    tracing::debug!("setting up oidc.html template");
    let oidc_html_template = HostOidcHtml { domain, swagger };
    let oidc_html = oidc_html_template.render()?;

    tracing::debug!("setting up events.js template");
    let events_js_template = HostEventsJs {
        version: env!("CARGO_PKG_VERSION"),
    };
    let events_js = events_js_template.render()?;

    let mut router = Router::new()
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
            "/auth.js",
            get(|| {
                ready((
                    StatusCode::OK,
                    [(CONTENT_TYPE, "text/javascript")],
                    HOST_AUTH_JS,
                ))
            }),
        )
        .route(
            "/events.js",
            get(move || {
                ready((
                    StatusCode::OK,
                    [(CONTENT_TYPE, "text/javascript")],
                    events_js.clone(),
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
            "/register",
            get(async move |Query(params): Query<ExternalClientParams>| -> Result<Response<_>, Fail> {
                let mut csp = if secure {
                    HOST_REGISTER_HTML_CSP
                } else {
                    HOST_REGISTER_HTML_INSECURE_CSP
                }
                    .to_string();

                params.integrity_check(&mut csp)?;

                Ok((
                    StatusCode::OK,
                    [
                        (CONTENT_TYPE, "text/html"),
                        (CONTENT_SECURITY_POLICY, csp.as_str()),
                    ],
                    register_html.clone(),
                )
                    .into_response())
            }),
        )
        .route(
            "/login",
            get(async move |Query(params): Query<ExternalClientParams>| -> Result<Response<_>, Fail> {
                let mut csp = if secure {
                    HOST_LOGIN_HTML_CSP
                } else {
                    HOST_LOGIN_HTML_INSECURE_CSP
                }
                    .to_string();

                params.integrity_check(&mut csp)?;

                Ok((
                    StatusCode::OK,
                    [
                        (CONTENT_TYPE, "text/html"),
                        (CONTENT_SECURITY_POLICY, csp.as_str()),
                    ],
                    login_html.clone(),
                )
                    .into_response())
            }),
        )
        .route(
            "/oidc",
            get(async move || {
                let csp = if secure {
                    HOST_OIDC_HTML_CSP
                } else {
                    HOST_OIDC_HTML_INSECURE_CSP
                }
                .to_string();

                (
                    StatusCode::OK,
                    [
                        (CONTENT_TYPE, "text/html"),
                        (CONTENT_SECURITY_POLICY, csp.as_str()),
                    ],
                    oidc_html.clone(),
                )
                    .into_response()
            }),
        );

    if let Some(events_router) = events::setup_routes(Some(&true), "/v1/events") {
        router = router.merge(events_router);
    }

    Ok(router)
}
