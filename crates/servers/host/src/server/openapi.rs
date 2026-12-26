// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::ops;
use ordinary_config::BUILD_DATE;
use ordinary_server_utils::ORDINARYD_SEMVER;
use utoipa::openapi::security::{Http, HttpAuthScheme, SecurityScheme};
use utoipa::{Modify, OpenApi};

pub const ROOT: &str = "root";
pub const HOST: &str = "host";
pub const APP: &str = "app";
pub const AUTH: &str = "auth";

const PACKAGE_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Ordinary API Server",
        description = format!("
## `ordinaryd-host`

<a href=/>home</a> | <a href=\"/console\">console</a>

<hr />

[![docs.rs](https://img.shields.io/docsrs/ordinary-host/{PACKAGE_VERSION})](https://docs.rs/ordinary-host/{PACKAGE_VERSION})
[![dependency status](https://img.shields.io/deps-rs/ordinary-host/{PACKAGE_VERSION})](https://deps.rs/crate/ordinary-host/{PACKAGE_VERSION})

### Access Token

Use the [Ordinary CLI](https://crates.io/crates/ordinary) to get an access token.

```sh
ordinary host accounts access get --min 15
```

<hr />

version: {} | build: {BUILD_DATE} | © 2026 Ordinary Authors

<hr />
", *ORDINARYD_SEMVER),
        contact(),
    ),
    modifiers(&Security),
    nest(
        (path = "/v1", api = OrdinaryV1ApiOpenApi),
    ),
    paths(ops::builtins::health),
    tags(
        (name = APP, description = "App API"),
        (name = HOST, description = "Host API"),
        (name = ROOT, description = "Root API"),
        (name = AUTH, description = "Auth API"),
    )
)]
pub struct ApiDoc;

struct Security;

impl Modify for Security {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        if let Some(components) = openapi.components.as_mut() {
            components.add_security_scheme(
                "invite",
                SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
            );

            components.add_security_scheme(
                "refresh",
                SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
            );

            components.add_security_scheme(
                "access",
                SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
            );
        }
    }
}

#[derive(OpenApi)]
#[openapi(paths(
    ops::accounts::oidc::start,
    ops::accounts::oidc::finish,
    ops::accounts::invite,
    ops::accounts::list,
    ops::accounts::delete,
    ops::accounts::registration_start,
    ops::accounts::registration_finish,
    ops::accounts::login_start,
    ops::accounts::login_finish,
    ops::accounts::access_get,
    ops::accounts::access_cookies,
    ops::accounts::password_reset_login_start,
    ops::accounts::password_reset_login_finish,
    ops::accounts::password_reset_registration_start,
    ops::accounts::password_reset_registration_finish,
    ops::accounts::password_forgot_start,
    ops::accounts::password_forgot_finish,
    ops::accounts::mfa_reset_totp_start,
    ops::accounts::mfa_reset_totp_finish,
    ops::accounts::mfa_lost_totp_start,
    ops::accounts::mfa_lost_totp_finish,
    ops::accounts::recovery_reset_codes_start,
    ops::accounts::recovery_reset_codes_finish,
    ops::accounts::account_delete_start,
    ops::accounts::account_delete_finish,
    ops::root::log_files_metadata,
    ops::root::log_files,
    ops::root::lock,
    ops::root::unlock,
    ops::app::log_files_metadata,
    ops::app::log_files,
    ops::app::deploy,
    ops::app::kill,
    ops::app::restart,
    ops::app::erase,
    ops::secrets::host_store,
    ops::secrets::app_store,
    ops::keys::host_dh_public_key,
    ops::keys::app_dh_public_key,
    ops::assets::metadata,
    ops::assets::write,
    ops::assets::delete,
    ops::database::items_list,
    ops::database::item_put,
    ops::functions::upload,
    ops::builtins::limits,
    ops::extensions::list,
    ops::extensions::app_list,
    ops::extensions::app_bin,
    ops::extensions::upload,
    ops::deploy::deploy,
))]
pub struct OrdinaryV1ApiOpenApi;
