use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{MatchedPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::{Form, Json};
use notatype::{flexbuffer_reader_to_json, json_to_flexbuffer_vec};

use base64::{Engine as B64Engine, engine::general_purpose::STANDARD as b64};

#[axum::debug_handler]
pub async fn invoke(State(state): State<Arc<crate::AppState>>, body: Bytes) -> impl IntoResponse {
    // todo: check origin for valid template.actions routes

    if let Some(idx) = body.get(0) {
        if let Some(action) = state.actions.get(*idx as usize) {
            if let Ok(res) = action.invoke(
                if body.len() > 1 { &body[1..] } else { &[] },
                &state.actions,
            ) {
                return (StatusCode::OK, res);
            }
        }
    }
    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn form(
    State(state): State<Arc<crate::AppState>>,
    path: MatchedPath,
    body: Form<serde_json::Value>,
) -> impl IntoResponse {
    // todo: check origin for valid template.actions routes

    // todo: check cookies for access/refresh tokens

    println!("{:?}", body);

    if let Some(idx) = state.action_route_map.get(path.as_str()) {
        if let Some(action) = state.actions.get(*idx) {
            // todo: translate body into action arguments
            // action.invoke(args, &state.actions)
        }
    }

    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}

#[axum::debug_handler]
pub async fn rest(
    State(state): State<Arc<crate::AppState>>,
    path: MatchedPath,
    headers: HeaderMap,
    body: Json<serde_json::Value>,
) -> impl IntoResponse {
    // todo: check origin for valid template.actions routes

    println!("{:?}", body);

    if let Some(idx) = state.action_route_map.get(path.as_str()) {
        if let Some(action) = state.actions.get(*idx) {
            let mut builder = flexbuffers::Builder::default();
            let mut payload_vec = builder.start_vector();

            // todo: convert body to flexbuffer and copy onto args vec

            if let Err(err) =
                json_to_flexbuffer_vec(&action.config.accepts, &body, &mut payload_vec)
            {
                println!("{err}");
                return (StatusCode::INTERNAL_SERVER_ERROR, "error!".to_string());
            }

            if let Some(check) = &action.config.protected {
                if let Some(val) = headers.get("authorization") {
                    if let Ok(str_val) = val.to_str() {
                        if let Some(b64_token) = str_val.strip_prefix("Ordinary ") {
                            if let Ok(token) = b64.decode(b64_token) {
                                match state.auth.verify_access_token(&token) {
                                    Ok(real_claims) => {
                                        if let Ok(claims_root) =
                                            flexbuffers::Reader::get_root(real_claims)
                                        {
                                            let mut claims_vec = payload_vec.start_vector();

                                            for field in &state.auth.config.access_token.claims {
                                                // todo: use the check to validate any claims

                                                field.kind.copy_to(
                                                    claims_root.as_vector().idx(field.idx as usize),
                                                    &mut claims_vec,
                                                );
                                            }

                                            claims_vec.end_vector();
                                        }
                                    }
                                    Err(err) => println!("{err}"),
                                }
                            }
                        }
                    }
                }
            }

            payload_vec.end_vector();

            match action.invoke(builder.view(), &state.actions) {
                Ok(res) => match flexbuffers::Reader::get_root(&res[..]) {
                    Ok(root) => {
                        let json_res = flexbuffer_reader_to_json(&action.config.returns, root);

                        return (StatusCode::OK, json_res.to_string());
                    }
                    Err(err) => println!("{err}"),
                },
                Err(err) => {
                    println!("{err}");
                }
            }
        }
    }

    (StatusCode::INTERNAL_SERVER_ERROR, "error!".to_string())
}
