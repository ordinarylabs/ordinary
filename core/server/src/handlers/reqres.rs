use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;

#[axum::debug_handler]
pub async fn handler(State(state): State<crate::State>, body: Bytes) -> impl IntoResponse {
    match match body[0] {
        0 => state.core.access_get(body),
        1 => state.core.group_assign(body),
        2 => state.core.group_create(body),
        3 => state.core.login_finish(body),
        4 => state.core.login_start(body),
        5 => match state.core.registration_finish(body) {
            Ok(_) => Ok(Bytes::new()),
            Err(err) => Err(err),
        },
        6 => state.core.registration_start(body),
        7 => state.core.storage_put(body),
        8 => state.core.storage_query(body),
        9 => state.core.storage_delete(body),
        _ => Err("unknown action".into()),
    } {
        Ok(val) => (StatusCode::OK, val),
        Err(err) => {
            log::error!("{err}");
            (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
        }
    }
}
