use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;

#[axum::debug_handler]
pub async fn registration_start(
    State(state): State<crate::State>,
    body: Bytes,
) -> impl IntoResponse {
    match state.core.registration_start(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn registration_finish(
    State(state): State<crate::State>,
    body: Bytes,
) -> impl IntoResponse {
    match state.core.registration_finish(body) {
        Ok(_) => (StatusCode::OK, Bytes::new()),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn login_start(State(state): State<crate::State>, body: Bytes) -> impl IntoResponse {
    match state.core.login_start(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn login_finish(State(state): State<crate::State>, body: Bytes) -> impl IntoResponse {
    match state.core.login_finish(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn access_get(State(state): State<crate::State>, body: Bytes) -> impl IntoResponse {
    match state.core.access_get(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn group_create(State(state): State<crate::State>, body: Bytes) -> impl IntoResponse {
    match state.core.group_create(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn group_assign(State(state): State<crate::State>, body: Bytes) -> impl IntoResponse {
    match state.core.group_assign(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn storage_put(State(state): State<crate::State>, body: Bytes) -> impl IntoResponse {
    match state.core.storage_put(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn storage_query(State(state): State<crate::State>, body: Bytes) -> impl IntoResponse {
    match state.core.storage_query(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn storage_delete(State(state): State<crate::State>, body: Bytes) -> impl IntoResponse {
    match state.core.storage_delete(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn execute(
    State(state): State<crate::State>,
    Path(plugin_name): Path<String>,
    body: Bytes,
) -> impl IntoResponse {
    if let Some(plugin) = state.plugins.get(&plugin_name) {
        match plugin.execute(&body.into()) {
            Ok(v) => return (StatusCode::OK, Bytes::copy_from_slice(&v)),
            Err(e) => {
                log::error!("{e}");
                return (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new());
            }
        }
    }

    (StatusCode::NOT_FOUND, Bytes::new())
}

#[axum::debug_handler]
pub async fn process(
    State(state): State<crate::State>,
    Path(template_name): Path<String>,
    body: Bytes,
) -> impl IntoResponse {
    if let Some(template) = state.templates.get(&template_name) {
        match template.process(body.into()) {
            Ok(v) => return (StatusCode::OK, Bytes::copy_from_slice(&v)),
            Err(e) => {
                log::error!("{e}");
                return (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new());
            }
        }
    }

    (StatusCode::NOT_FOUND, Bytes::new())
}
