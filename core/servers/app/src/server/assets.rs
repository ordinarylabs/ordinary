// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::server::middleware::apply_custom_to_router;
use crate::server::{OrdinaryAppRouter, OrdinaryAppServerState, ops};
use axum::Router;
use axum::routing::get;
use ordinary_config::OrdinaryConfig;
use std::sync::Arc;

pub(crate) fn setup_router(
    config: &Arc<OrdinaryConfig>,
    state: &Arc<OrdinaryAppServerState>,
    api_domain: Option<&str>,
    forwarded_by: &str,
    forwarded_proto: &str,
) -> Option<OrdinaryAppRouter> {
    if let Some(assets) = &config.assets {
        let mut router = Router::new();

        // todo: handle timeouts

        let base_route = if assets.base_route == "/" {
            ""
        } else {
            assets.base_route.as_str()
        };

        router = router.route(&format!("{base_route}/{{*path}}"), get(ops::assets::get));

        if assets.append_index_html == Some(true) && assets.skip_base_route_index_html != Some(true)
        {
            if base_route.is_empty() {
                router = router.route("/", get(ops::assets::get));
            } else {
                router = router
                    .route(base_route, get(ops::assets::get))
                    .route(&format!("{base_route}/"), get(ops::assets::get));
            }
        }

        if let Some(names) = &assets.middlewares {
            router = apply_custom_to_router(
                router,
                config,
                state,
                names,
                config.domain.clone(),
                forwarded_by.to_string(),
                forwarded_proto.to_string(),
                api_domain,
            );
        }

        Some(router)
    } else {
        None
    }
}
