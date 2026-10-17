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
    "/generated/api/favicon.svg"
));

pub const HOST_AUTH_JS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/api/js/auth.js"
));

#[derive(Template)]
#[template(path = "js/events.js")]
pub struct HostEventsJs<'a> {
    pub version: &'a str,
}

pub const HOST_STYLES_CSS: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/api/styles.css"
));

#[derive(Template)]
#[template(path = "index.html")]
pub struct HostIndexHtml<'a> {
    pub domain: &'a str,
    pub server: &'a str,
    pub swagger: bool,
}

pub const HOST_INDEX_HTML_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/api/index.html.csp"
));

pub const HOST_INDEX_HTML_INSECURE_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/api/index.html.insecure.csp"
));

#[derive(Template)]
#[template(path = "register.html")]
pub struct HostRegisterHtml<'a> {
    pub domain: &'a str,
    pub swagger: bool,
    pub oidc_providers: Vec<OidcProvider>,
    pub invite_token_link: &'a str,
}

pub const HOST_REGISTER_HTML_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/api/register.html.csp"
));

pub const HOST_REGISTER_HTML_INSECURE_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/api/register.html.insecure.csp"
));

#[derive(Template)]
#[template(path = "login.html")]
pub struct HostLoginHtml<'a> {
    pub domain: &'a str,
    pub swagger: bool,
    pub oidc_providers: Vec<OidcProvider>,
}

pub const HOST_LOGIN_HTML_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/api/login.html.csp"
));

pub const HOST_LOGIN_HTML_INSECURE_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/api/login.html.insecure.csp"
));

#[derive(Template)]
#[template(path = "oidc.html")]
pub struct HostOidcHtml<'a> {
    pub domain: &'a str,
    pub swagger: bool,
}

pub const HOST_OIDC_HTML_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/api/oidc.html.csp"
));

pub const HOST_OIDC_HTML_INSECURE_CSP: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/generated/api/oidc.html.insecure.csp"
));
