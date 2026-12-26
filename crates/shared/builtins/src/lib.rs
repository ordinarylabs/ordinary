#![cfg_attr(docsrs, feature(doc_cfg))]
#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]

// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use askama::Template;
use ordinary_config::OidcProvider;

pub const APP_V1_JS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/app/v1/js/index.js"
));

pub const APP_V1_JS_PX: &str = "import { px } from '/.ordinary/v1/js'; px();";

// generated with https://singlecolorimage.com where generated results are
// licenced under https://creativecommons.org/publicdomain/zero/1.0/
pub const IMG_PX: &[u8] =
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/generated/img/px.png"));

pub const V1_WASM: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/v1/wasm/client.wasm"
));

pub const HOST_FAVICON: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/host/favicon.svg"
));

pub const HOST_AUTH_JS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/host/js/auth.js"
));

#[derive(Template)]
#[template(path = "js/events.js")]
pub struct HostEventsJs<'a> {
    pub version: &'a str,
}

#[derive(Template)]
#[template(path = "js/console.js")]
pub struct HostConsoleJs<'a> {
    pub version: &'a str,
}

#[derive(Template)]
#[template(path = "js/embedded.js")]
pub struct HostEmbeddedJs<'a> {
    pub version: &'a str,
    pub parent_origin: &'a str,
}

#[derive(Template)]
#[template(path = "js/wrapper.js")]
pub struct HostWrapperJs<'a> {
    pub version: &'a str,
}

#[derive(Template)]
#[template(path = "js/main.js")]
pub struct HostMainJs<'a> {
    pub version: &'a str,
}

pub const HOST_STYLES_CSS: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/host/styles.css"
));

#[derive(Template)]
#[template(path = "index.html")]
pub struct HostIndexHtml<'a> {
    pub version: &'a str,
    pub git: &'a str,
    pub build_date: &'a str,
    pub domain: &'a str,
    pub server: &'a str,
    pub swagger: bool,
}

pub const HOST_INDEX_HTML_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/host/index.html.csp"
));

pub const HOST_INDEX_HTML_INSECURE_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/host/index.html.insecure.csp"
));

#[derive(Template)]
#[template(path = "account.html")]
pub struct HostAccountHtml<'a> {
    pub version: &'a str,
    pub git: &'a str,
    pub build_date: &'a str,
    pub domain: &'a str,
    pub server: &'a str,
    pub swagger: bool,
}

pub const HOST_ACCOUNT_HTML_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/host/account.html.csp"
));

pub const HOST_ACCOUNT_HTML_INSECURE_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/host/account.html.insecure.csp"
));

#[derive(Template)]
#[template(path = "logout.html")]
pub struct HostLogoutHtml<'a> {
    pub version: &'a str,
    pub git: &'a str,
    pub build_date: &'a str,
    pub domain: &'a str,
    pub server: &'a str,
    pub swagger: bool,
}

pub const HOST_LOGOUT_HTML_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/host/logout.html.csp"
));

pub const HOST_LOGOUT_HTML_INSECURE_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/host/logout.html.insecure.csp"
));

#[derive(Template)]
#[template(path = "register.html")]
pub struct HostRegisterHtml<'a> {
    pub version: &'a str,
    pub git: &'a str,
    pub build_date: &'a str,
    pub domain: &'a str,
    pub swagger: bool,
    pub oidc_providers: Vec<OidcProvider>,
    pub invite_token_link: &'a str,
}

pub const HOST_REGISTER_HTML_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/host/register.html.csp"
));

pub const HOST_REGISTER_HTML_INSECURE_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/host/register.html.insecure.csp"
));

#[derive(Template)]
#[template(path = "login.html")]
pub struct HostLoginHtml<'a> {
    pub version: &'a str,
    pub git: &'a str,
    pub build_date: &'a str,
    pub domain: &'a str,
    pub swagger: bool,
    pub oidc_providers: Vec<OidcProvider>,
}

pub const HOST_LOGIN_HTML_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/host/login.html.csp"
));

pub const HOST_LOGIN_HTML_INSECURE_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/host/login.html.insecure.csp"
));

#[derive(Template)]
#[template(path = "oidc.html")]
pub struct HostOidcHtml<'a> {
    pub version: &'a str,
    pub git: &'a str,
    pub build_date: &'a str,
    pub domain: &'a str,
    pub swagger: bool,
}

pub const HOST_OIDC_HTML_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/host/oidc.html.csp"
));

pub const HOST_OIDC_HTML_INSECURE_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/host/oidc.html.insecure.csp"
));

#[derive(Template)]
#[template(path = "console.html")]
pub struct HostConsoleHtml<'a> {
    pub version: &'a str,
    pub git: &'a str,
    pub build_date: &'a str,
    pub domain: &'a str,
    pub swagger: bool,
}

pub const HOST_CONSOLE_HTML_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/host/console.html.csp"
));

pub const HOST_CONSOLE_HTML_INSECURE_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/host/console.html.insecure.csp"
));
