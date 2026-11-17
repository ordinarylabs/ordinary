// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::server::OrdinaryAppRouter;
use axum::Router;
use axum::response::Redirect;
use axum::routing::get;
use ordinary_config::{OrdinaryAppConfig, RedirectMethod};
use regex::Regex;
use std::sync::Arc;

pub fn setup_routes(config: &Arc<OrdinaryAppConfig>) -> Option<OrdinaryAppRouter> {
    if let Some(http_config) = &config.http
        && let Some(redirects) = &http_config.redirects
        && let Some(route_redirects) = &redirects.route
    {
        let mut redirect_router = Router::new();

        for route_redirect in route_redirects {
            let re_rule = route_redirect.rule.0.clone();
            let replace_all_rule = route_redirect.rule.1.clone();

            let method = route_redirect.method.clone();

            match Regex::new(re_rule.as_str()) {
                Ok(re) => {
                    redirect_router = redirect_router.route(
                        &route_redirect.condition,
                        get(async move |req: axum::extract::Request| {
                            let path = req.uri().path();
                            let redirect_path = re.replace_all(path, replace_all_rule.as_str());

                            match method {
                                RedirectMethod::Permanent => Redirect::permanent(&redirect_path),
                                RedirectMethod::Temporary => Redirect::temporary(&redirect_path),
                            }
                        }),
                    );
                }
                Err(err) => {
                    tracing::error!(%err, file = %file!(), line = %line!());
                }
            }
        }

        return Some(redirect_router);
    }

    None
}
