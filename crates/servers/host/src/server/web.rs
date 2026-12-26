// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::OrdinaryHostServerState;
use askama::Template;
use axum::extract::{ConnectInfo, MatchedPath, Path, Query, State};
use axum::http::header::{CONTENT_SECURITY_POLICY, CONTENT_TYPE};
use axum::http::{HeaderName, HeaderValue, Method, Response, StatusCode, Uri};
use axum::response::{IntoResponse, Redirect};
use axum::routing::{any, get};
use axum::{Extension, Router};
use axum_extra::extract::CookieJar;
use bytes::Bytes;
use hyper::HeaderMap;
use hyper::header::{ACCESS_CONTROL_ALLOW_CREDENTIALS, ACCESS_CONTROL_ALLOW_ORIGIN, AUTHORIZATION};
use ordinary_builtins::{
    HOST_ACCOUNT_HTML_CSP, HOST_ACCOUNT_HTML_INSECURE_CSP, HOST_AUTH_JS, HOST_CONSOLE_HTML_CSP,
    HOST_CONSOLE_HTML_INSECURE_CSP, HOST_FAVICON, HOST_INDEX_HTML_CSP,
    HOST_INDEX_HTML_INSECURE_CSP, HOST_LOGIN_HTML_CSP, HOST_LOGIN_HTML_INSECURE_CSP,
    HOST_LOGOUT_HTML_CSP, HOST_LOGOUT_HTML_INSECURE_CSP, HOST_OIDC_HTML_CSP,
    HOST_OIDC_HTML_INSECURE_CSP, HOST_REGISTER_HTML_CSP, HOST_REGISTER_HTML_INSECURE_CSP,
    HOST_STYLES_CSS, HostAccountHtml, HostConsoleHtml, HostConsoleJs, HostEmbeddedJs, HostEventsJs,
    HostIndexHtml, HostLoginHtml, HostLogoutHtml, HostMainJs, HostOidcHtml, HostRegisterHtml,
    HostWrapperJs, IMG_PX, V1_WASM,
};
use ordinary_config::{
    BUILD_DATE, COMMIT_HASH, OidcProvider, STANDARD_HTTP_PORT, STANDARD_HTTPS_PORT,
};
use ordinary_server_utils::tcp::Sni;
use ordinary_server_utils::{CROSS_ORIGIN_RESOURCE_POLICY, Fail, SERVER, events, get_host_fwd};
use serde::Deserialize;
use std::future::ready;
use std::net::SocketAddr;
use std::str::FromStr;
use std::sync::Arc;
use tower_http::request_id::RequestId;
use utoipa::IntoParams;

#[derive(Deserialize, IntoParams)]
pub struct DomainParam {
    #[serde(alias = "d")]
    domain: String,
}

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
pub fn setup_routes(
    domain: &str,
    port: u16,
    swagger: bool,
    invite_token_link: &str,
    secure: bool,
    oidc_providers: Vec<OidcProvider>,
) -> anyhow::Result<Router<Arc<OrdinaryHostServerState>>> {
    tracing::debug!("setting up index.html template");
    let index_html_template = HostIndexHtml {
        version: env!("CARGO_PKG_VERSION"),
        git: COMMIT_HASH,
        build_date: BUILD_DATE,
        domain,
        server: SERVER,
        swagger,
    };
    let index_html = index_html_template.render()?;

    tracing::debug!("setting up account.html template");
    let account_html_template = HostAccountHtml {
        version: env!("CARGO_PKG_VERSION"),
        git: COMMIT_HASH,
        build_date: BUILD_DATE,
        domain,
        server: SERVER,
        swagger,
    };
    let account_html = account_html_template.render()?;

    tracing::debug!("setting up logout.html template");
    let logout_html_template = HostLogoutHtml {
        version: env!("CARGO_PKG_VERSION"),
        git: COMMIT_HASH,
        build_date: BUILD_DATE,
        domain,
        server: SERVER,
        swagger,
    };
    let logout_html = logout_html_template.render()?;

    tracing::debug!("setting up register.html template");
    let register_html_template = HostRegisterHtml {
        version: env!("CARGO_PKG_VERSION"),
        git: COMMIT_HASH,
        build_date: BUILD_DATE,
        domain,
        swagger,
        oidc_providers: oidc_providers.clone(),
        invite_token_link,
    };
    let register_html = register_html_template.render()?;

    tracing::debug!("setting up login.html template");
    let login_html_template = HostLoginHtml {
        version: env!("CARGO_PKG_VERSION"),
        git: COMMIT_HASH,
        build_date: BUILD_DATE,
        domain,
        swagger,
        oidc_providers,
    };
    let login_html = login_html_template.render()?;

    tracing::debug!("setting up oidc.html template");
    let oidc_html_template = HostOidcHtml {
        version: env!("CARGO_PKG_VERSION"),
        git: COMMIT_HASH,
        build_date: BUILD_DATE,
        domain,
        swagger,
    };
    let oidc_html = oidc_html_template.render()?;

    tracing::debug!("setting up console.html template");
    let console_html_template = HostConsoleHtml {
        version: env!("CARGO_PKG_VERSION"),
        git: COMMIT_HASH,
        build_date: BUILD_DATE,
        domain,
        swagger,
    };
    let console_html = console_html_template.render()?;

    tracing::debug!("setting up events.js template");
    let events_js_template = HostEventsJs {
        version: env!("CARGO_PKG_VERSION"),
    };
    let events_js = events_js_template.render()?;

    tracing::debug!("setting up console.js template");
    let console_js_template = HostConsoleJs {
        version: env!("CARGO_PKG_VERSION"),
    };
    let console_js = console_js_template.render()?;

    tracing::debug!("setting up embedded.js template");
    let http = if secure { "https://" } else { "http://" };
    let embedded_js_template = HostEmbeddedJs {
        version: env!("CARGO_PKG_VERSION"),
        parent_origin: if port == STANDARD_HTTP_PORT || port == STANDARD_HTTPS_PORT {
            &format!("{http}{domain}")
        } else {
            &format!("{http}{domain}:{port}")
        },
    };
    let embedded_js = embedded_js_template.render()?;

    tracing::debug!("setting up wrapper.js template");
    let wrapper_js_template = HostWrapperJs {
        version: env!("CARGO_PKG_VERSION"),
    };
    let wrapper_js = wrapper_js_template.render()?;

    tracing::debug!("setting up main.js template");
    let main_js_template = HostMainJs {
        version: env!("CARGO_PKG_VERSION"),
    };
    let main_js = main_js_template.render()?;

    let console_route = get(
        move |State(state): State<Arc<OrdinaryHostServerState>>, jar: CookieJar| {
            let console_name = if state.secure {
                "__Secure-ORDINARY-CONSOLE"
            } else {
                "ORDINARY-CONSOLE"
            };

            if jar.get(console_name).is_none() {
                return ready(Redirect::to("/login").into_response());
            }

            ready(
                (
                    StatusCode::OK,
                    [
                        (CONTENT_TYPE, mime::TEXT_HTML.as_ref()),
                        (
                            CONTENT_SECURITY_POLICY,
                            if secure {
                                HOST_CONSOLE_HTML_CSP
                            } else {
                                HOST_CONSOLE_HTML_INSECURE_CSP
                            },
                        ),
                    ],
                    console_html.clone(),
                )
                    .into_response(),
            )
        },
    );

    let mut router = Router::new()
        .route(
            "/favicon.svg",
            get(|| {
                ready((
                    StatusCode::OK,
                    [(CONTENT_TYPE, mime::IMAGE_SVG.as_ref())],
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
                    [(CONTENT_TYPE, mime::TEXT_JAVASCRIPT.as_ref())],
                    HOST_AUTH_JS,
                ))
            }),
        )
        .route(
            "/events.js",
            get(move || {
                ready((
                    StatusCode::OK,
                    [(CONTENT_TYPE, mime::TEXT_JAVASCRIPT.as_ref())],
                    events_js.clone(),
                ))
            }),
        )
        .route("/px.png", get(|| async {
            (
                StatusCode::OK,
                [
                    (CONTENT_TYPE, mime::IMAGE_PNG.as_ref()),
                ],
                IMG_PX,
            )
        }))
        .route("/console.js", get(move || {
            ready((
                StatusCode::OK,
                [(CONTENT_TYPE, mime::TEXT_JAVASCRIPT.as_ref())],
                console_js.clone(),
            ))
        }))
        .route("/embedded.js", get(move || {
            ready((
                StatusCode::OK,
                [(CONTENT_TYPE, mime::TEXT_JAVASCRIPT.as_ref()), (ACCESS_CONTROL_ALLOW_CREDENTIALS, "true"), (ACCESS_CONTROL_ALLOW_ORIGIN, "null")],
                embedded_js.clone(),
            ))
        }))
        .route("/wrapper.js", get(move || {
            ready((
                StatusCode::OK,
                [(CONTENT_TYPE, mime::TEXT_JAVASCRIPT.as_ref())],
                wrapper_js.clone(),
            ))
        }))
        .route("/main.js", get(move || {
            ready((
                StatusCode::OK,
                [(CONTENT_TYPE, mime::TEXT_JAVASCRIPT.as_ref())],
                main_js.clone(),
            ))
        }))
        .route(
            "/styles.css",
            get(|| {
                ready((
                    StatusCode::OK,
                    [(CONTENT_TYPE, mime::TEXT_CSS_UTF_8.as_ref())],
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
                        (CONTENT_TYPE, mime::TEXT_HTML_UTF_8.as_ref()),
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
            "/account",
            get(move || {
                ready((
                    StatusCode::OK,
                    [
                        (CONTENT_TYPE, mime::TEXT_HTML.as_ref()),
                        (
                            CONTENT_SECURITY_POLICY,
                            if secure {
                                HOST_ACCOUNT_HTML_CSP
                            } else {
                                HOST_ACCOUNT_HTML_INSECURE_CSP
                            },
                        ),
                    ],
                    account_html.clone(),
                ))
            }),
        )
        .route(
            "/logout",
            get(move || {
                ready((
                    StatusCode::OK,
                    [
                        (CONTENT_TYPE, mime::TEXT_HTML.as_ref()),
                        (
                            CONTENT_SECURITY_POLICY,
                            if secure {
                                HOST_LOGOUT_HTML_CSP
                            } else {
                                HOST_LOGOUT_HTML_INSECURE_CSP
                            },
                        ),
                    ],
                    logout_html.clone(),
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
                        (CONTENT_TYPE, mime::TEXT_HTML.as_ref()),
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
                        (CONTENT_TYPE, mime::TEXT_HTML.as_ref()),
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
                        (CONTENT_TYPE, mime::TEXT_HTML.as_ref()),
                        (CONTENT_SECURITY_POLICY, csp.as_str()),
                    ],
                    oidc_html.clone(),
                )
                    .into_response()
            }),
        )
        .route(
            "/console",
            console_route.clone(),
        )
        .route(
            "/console/",
            console_route.clone(),
        )
        .route(
            "/console/{*path}",
            console_route,
        )
        .route(
            "/x/{name}/{*path}",
            any(extension_admin),
        )
        .route(
            "/x/{name}/",
            any(extension_admin),
        )
        .route("/x/{name}/px.png", get(async |State(state): State<Arc<OrdinaryHostServerState>>, Query(DomainParam { domain }): Query<DomainParam>| {
            if state.servers.get_app_opt(&domain).await.is_none() {
                return Err(Fail::NotFound("app not found"));
            }

            Ok((
                StatusCode::OK,
                [
                    (CONTENT_TYPE, HeaderValue::from_static(mime::IMAGE_PNG.as_ref())),
                    (CROSS_ORIGIN_RESOURCE_POLICY, HeaderValue::from_static("cross-origin")),
                ],
                IMG_PX,
            ))
        }));

    if let Some(events_router) = events::setup_routes(Some(&true), "/v1/events") {
        router = router.merge(events_router);
    }

    Ok(router)
}

#[expect(clippy::too_many_arguments)]
async fn extension_admin(
    State(state): State<Arc<OrdinaryHostServerState>>,
    addr: ConnectInfo<SocketAddr>,
    matched_path: MatchedPath,
    Path(segments): Path<Vec<String>>,
    Query(DomainParam { domain }): Query<DomainParam>,
    sni: Option<Extension<Sni>>,
    request_id: Option<Extension<RequestId>>,
    headers: HeaderMap,
    method: Method,
    uri: Uri,
    jar: CookieJar,
    body: Bytes,
) -> Result<impl IntoResponse, Fail> {
    let Some(name) = segments.first() else {
        return Err(Fail::BadRequest("no 'name' segment on path".into()));
    };

    let perms = if headers.contains_key(AUTHORIZATION) {
        match crate::server::auth::get_perms(&state, &headers, domain.as_str()) {
            Ok(perms) => Some(perms),
            Err(code) => return Ok(code.into_response()),
        }
    } else {
        let extension_name = if state.secure {
            "__Secure-ORDINARY-EXTENSION"
        } else {
            "ORDINARY-EXTENSION"
        };

        if jar.get(extension_name).is_none() {
            return Err(Fail::Unauthorized("no extension cookie"));
        }

        None
    };

    let Some(app) = state.servers.get_app_opt(&domain).await else {
        return Err(Fail::NotFound("app not found"));
    };

    let Some(extension) = app.inner.get_extension(name) else {
        return Err(Fail::NotFound("extension not found"));
    };

    let sni = sni.map(|s| s.0);
    let host = get_host_fwd(&headers, &uri, sni.as_ref())?;

    let Some(rid) =
        request_id.and_then(|v| v.header_value().to_str().map(ToString::to_string).ok())
    else {
        tracing::error!(file = %file!(), line = %line!(), "no rid");
        return Ok(StatusCode::BAD_REQUEST.into_response());
    };

    let mut path = segments.get(1).map_or("/".to_string(), ToOwned::to_owned);
    if !path.starts_with('/') {
        path.insert(0, '/');
    }

    let (res, code, metadata) = match extension
        .admin(
            &app.inner.config,
            perms.as_deref(),
            &addr.ip(),
            addr.port(),
            host,
            &method,
            rid.as_str(),
            &headers,
            &path,
            matched_path.as_str(),
            vec![("name".into(), name.clone()), ("path".into(), path.clone())],
            uri.query(),
            if body.is_empty() {
                None
            } else {
                Some(body.to_vec())
            },
        )
        .await
    {
        Ok(res) => res,
        Err(err) => {
            tracing::error!(%err, file = %file!(), line = %line!());
            return Ok(StatusCode::INTERNAL_SERVER_ERROR.into_response());
        }
    };

    let status_code = match StatusCode::from_u16(code) {
        Ok(sc) => sc,
        Err(err) => {
            tracing::error!(%err, file = %file!(), line = %line!());
            return Ok(StatusCode::INTERNAL_SERVER_ERROR.into_response());
        }
    };

    let mut header_map = HeaderMap::with_capacity(metadata.len());

    for (key, val) in metadata {
        header_map.insert(key.parse::<HeaderName>()?, val.parse::<HeaderValue>()?);
    }

    Ok((status_code, header_map, res).into_response())
}
