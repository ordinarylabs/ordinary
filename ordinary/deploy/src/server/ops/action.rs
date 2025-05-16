use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;

use base64::{Engine, engine::general_purpose::STANDARD as b64};

use std::sync::Arc;

#[axum::debug_handler]
pub async fn install(
    State(state): State<Arc<crate::server::ServerState>>,
    Path((domain, path)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    // if let Ok(span_id) = state.monitor.open_span() {
    if let Some(access_token) = headers.get("authorization") {
        if let Ok(access_token) = b64.decode(access_token) {
            // state.monitor.write_event(&span_id, 0, 0, 0, "hello");
            println!("{:?}", access_token);
        }
    }

    if let Ok(idx) = path.parse::<u8>() {
        println!("{idx}");

        let apps = state.apps.lock();

        if let Some((_, _, app)) = apps.get(&domain) {
            if let Err(err) = app.set_action(idx, &body[..]) {
                println!("{err}");
            } else {
                // state.monitor.close_span(&span_id);
                return (StatusCode::OK, Bytes::new());
            }
        }
    }

    // state.monitor.close_span(&span_id);
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
    // } else {
    //     (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
    // }
}
