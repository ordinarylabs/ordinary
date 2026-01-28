use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use hyper::HeaderMap;

use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
pub struct Params {
    domain: String,
}

pub async fn invite(
    State(state): State<Arc<crate::server::ServerState>>,
    Query(query): Query<Params>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("admin");
    let span = span.in_scope(|| tracing::info_span!("accounts"));
    let span = span.in_scope(|| tracing::info_span!("invite"));

    span.in_scope(|| {
        let account = match crate::server::check_ordinary_auth(&state, &headers, 0, &query.domain) {
            Ok(account) => account,
            Err(code) => return (code, Bytes::new()),
        };

        tracing::info!("inviting");

        let Some(invite_config) = &state.auth.config.invite else {
            return (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new());
        };

        let Some(claims) = &invite_config.claims else {
            return (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new());
        };

        let mut builder = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
        let mut builder_vec = builder.start_vector();

        let Ok(claims_reader) = flexbuffers::Reader::get_root(&body[..]) else {
            return (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new());
        };

        let claims_vec = claims_reader.as_vector();

        // gap for system claims
        builder_vec.push(());

        for claim in claims {
            if claim.idx == 1 {
                builder_vec.push(claims_vec.idx(0).as_str());
            } else if claim.idx == 2 {
                builder_vec.push(query.domain.as_str());
            } else if claim.idx == 3
                && let Err(err) = claim
                    .kind
                    .copy_to(&claims_vec.idx(1), &mut builder_vec, None)
            {
                tracing::error!(%err);
                return (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new());
            }
        }

        builder_vec.end_vector();

        match state
            .auth
            .admin_invite_get(&query.domain, &account, Some(builder.view()))
        {
            Ok(v) => (StatusCode::OK, v),
            Err(err) => {
                tracing::error!(%err);
                (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
            }
        }
    })
}

pub async fn list(
    State(state): State<Arc<crate::server::ServerState>>,
    Query(query): Query<Params>,
    headers: HeaderMap,
    _body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("admin");
    let span = span.in_scope(|| tracing::info_span!("accounts"));
    let span = span.in_scope(|| tracing::info_span!("list"));

    span.in_scope(|| {
        tracing::info!("listing");

        let _account = match crate::server::check_ordinary_auth(&state, &headers, 1, &query.domain)
        {
            Ok(account) => account,
            Err(code) => return (code, Bytes::new()),
        };

        // todo: list all admin accounts

        (StatusCode::OK, Bytes::new())
    })
}

pub async fn delete(
    State(state): State<Arc<crate::server::ServerState>>,
    Query(query): Query<Params>,
    headers: HeaderMap,
    _body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("admin");
    let span = span.in_scope(|| tracing::info_span!("accounts"));
    let span = span.in_scope(|| tracing::info_span!("delete"));

    span.in_scope(|| {
        tracing::info!("deleting");

        let _account = match crate::server::check_ordinary_auth(&state, &headers, 0, &query.domain)
        {
            Ok(account) => account,
            Err(code) => return (code, Bytes::new()),
        };

        // todo: delete admin account

        (StatusCode::OK, Bytes::new())
    })
}
