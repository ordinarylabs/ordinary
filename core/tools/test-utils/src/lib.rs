#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::missing_errors_doc, clippy::cast_precision_loss)]

// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

pub fn init_tracing_subscriber(name: &str) {
    let log_level_str = "DEBUG".to_string();

    let mut directives = vec![
        ("ordinaryd", &log_level_str),            // daemon
        ("ordinary_modify", &log_level_str),      // modify
        ("ordinary_types", &log_level_str),       // types
        ("ordinary_build", &log_level_str),       // build
        ("ordinary_build_utils", &log_level_str), // build_utils
        ("ordinary_test_utils", &log_level_str),  // test_utils
        ("ordinary_builtins", &log_level_str),    // builtins
        ("ordinary_assets", &log_level_str),      // assets
        ("ordinary_doctor", &log_level_str),      // doctor
        ("ordinary_studio", &log_level_str),      // studio
        ("ordinary_utils", &log_level_str),       // utils
        ("ordinary_auth", &log_level_str),        // auth
        ("ordinary_api", &log_level_str),         // api
        ("ordinary_app", &log_level_str),         // app
        ("ordinary_template", &log_level_str),    // templates
        ("ordinary_action", &log_level_str),      // actions
        ("ordinary_integration", &log_level_str), // integrations
        ("ordinary_storage", &log_level_str),     // storage
        ("ordinary_monitor", &log_level_str),     // monitor
        ("ordinary_config", &log_level_str),      // config
        ("tower_http", &log_level_str),           // http
    ];

    directives.push((name, &log_level_str));

    let mut directives_string = format!("ordinary={}", &log_level_str);

    for (lib, lvl) in &directives {
        directives_string = format!("{directives_string},{lib}={lvl}");
    }

    let layer = tracing_subscriber::fmt::layer()
        .with_target(false)
        .with_writer(std::io::stderr);

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| directives_string.into()),
        )
        .with(layer)
        .init();
}
