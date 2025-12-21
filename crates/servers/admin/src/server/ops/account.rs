use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use hyper::HeaderMap;

use std::sync::Arc;

pub async fn invite(
    State(state): State<Arc<crate::server::ServerState>>,
    Path(domain): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("invite_admin_account");

    span.in_scope(|| {
        let account = match crate::server::check_ordinary_auth(&state, &headers, 0, &domain) {
            Ok(account) => account,
            Err(code) => return (code, Bytes::new()),
        };

        tracing::info!(account, "inviting");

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
                builder_vec.push(domain.as_str());
            } else if claim.idx == 3
                && let Err(err) = claim.kind.copy_to(&claims_vec.idx(1), &mut builder_vec)
            {
                tracing::error!(%err);
                return (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new());
            }
        }

        builder_vec.end_vector();

        match state
            .auth
            .admin_invite_get(&domain, &account, Some(builder.view()))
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
    headers: HeaderMap,
    Path(domain): Path<String>,
    _body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("list_admin_accounts");

    span.in_scope(|| {
        tracing::info!("listing");

        let _domain = match crate::server::check_ordinary_auth(&state, &headers, 1, &domain) {
            Ok(domain) => domain,
            Err(code) => return (code, Bytes::new()),
        };

        // todo: list all admin accounts

        (StatusCode::OK, Bytes::new())
    })
}

pub async fn delete(
    State(state): State<Arc<crate::server::ServerState>>,
    headers: HeaderMap,
    Path(domain): Path<String>,
    _body: Bytes,
) -> impl IntoResponse {
    let span = tracing::info_span!("delete_admin_account");

    span.in_scope(|| {
        tracing::info!("deleting");

        let _domain = match crate::server::check_ordinary_auth(&state, &headers, 0, &domain) {
            Ok(domain) => domain,
            Err(code) => return (code, Bytes::new()),
        };

        // todo: delete admin account

        (StatusCode::OK, Bytes::new())
    })
}
