use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;

#[axum::debug_handler]
pub async fn registration_start(
    State(state): State<Arc<crate::AppState>>,
    body: Bytes,
) -> impl IntoResponse {
    match state.auth.registration_start(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn registration_finish(
    State(state): State<Arc<crate::AppState>>,
    body: Bytes,
) -> impl IntoResponse {
    match state.auth.registration_finish(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn login_start(
    State(state): State<Arc<crate::AppState>>,
    body: Bytes,
) -> impl IntoResponse {
    match state.auth.login_start(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn login_finish(
    State(state): State<Arc<crate::AppState>>,
    body: Bytes,
) -> impl IntoResponse {
    match state.auth.login_finish(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn access_get(
    State(state): State<Arc<crate::AppState>>,
    body: Bytes,
) -> impl IntoResponse {
    match state.auth.access_get(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn group_create(
    State(state): State<Arc<crate::AppState>>,
    body: Bytes,
) -> impl IntoResponse {
    match state.auth.group_create(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn group_assign(
    State(state): State<Arc<crate::AppState>>,
    body: Bytes,
) -> impl IntoResponse {
    match state.auth.group_assign(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn storage_put(
    State(state): State<Arc<crate::AppState>>,
    body: Bytes,
) -> impl IntoResponse {
    // will need to support JSON records
    match state.storage.put(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn storage_query(
    State(state): State<Arc<crate::AppState>>,
    body: Bytes,
) -> impl IntoResponse {
    match state.storage.query(body) {
        // ?? will also need to support JSON
        Ok(v) => match v.flexbuffer() {
            Ok(v) => (StatusCode::OK, v),
            Err(e) => {
                log::error!("{e}");
                (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
            }
        },
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn storage_delete(
    State(state): State<Arc<crate::AppState>>,
    body: Bytes,
) -> impl IntoResponse {
    match state.storage.delete(body) {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => {
            log::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}

#[axum::debug_handler]
pub async fn invoke(
    State(state): State<Arc<crate::AppState>>,
    Path(extension_name): Path<String>,
    body: Bytes,
) -> impl IntoResponse {
    let extensions = state.extensions.read();

    if let Some(extension) = extensions.get(&extension_name) {
        match extension.execute(&body.into()) {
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
pub async fn call(
    State(state): State<Arc<crate::AppState>>,
    Path(integration_name): Path<String>,
    body: Bytes,
) -> impl IntoResponse {
    if let Some(integration) = state.access_integration(&integration_name) {
        match integration.flexbuffer(&body).await {
            Ok(v) => return (StatusCode::OK, v),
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
    State(state): State<Arc<crate::AppState>>,
    Path(template_name): Path<String>,
    body: Bytes,
) -> impl IntoResponse {
    let templates = state.templates.read();

    if let Some(template) = templates.get(&template_name) {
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
