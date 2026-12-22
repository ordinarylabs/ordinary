// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

/// generated
use bytes::Bytes;
use ordinary_auth::{AuthClient, OrdinaryAccount};
use ordinary_types::{Kind, flexbuffer_reader_to_json, json_to_flexbuffer_vec};
use std::error::Error;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct RegistrationStartReq {
    client_state: Vec<u8>,
    request: Vec<u8>,
}

#[wasm_bindgen]
impl RegistrationStartReq {
    #[wasm_bindgen(getter)]
    pub fn client_state(&self) -> Vec<u8> {
        self.client_state.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn request(&self) -> Vec<u8> {
        self.request.clone()
    }
}

#[wasm_bindgen]
pub fn registration_start_req(
    account: String,
    password: Vec<u8>,
) -> Result<RegistrationStartReq, String> {
    match AuthClient::registration_start_req(
        &OrdinaryAccount::Internal(account.as_str()),
        &password,
    ) {
        Ok((client_state, request)) => Ok(RegistrationStartReq {
            client_state,
            request: request.to_vec(),
        }),
        Err(err) => Err(err.to_string()),
    }
}

#[wasm_bindgen]
pub struct RegistrationFinishReq {
    private_key: Vec<u8>,
    request: Vec<u8>,
}

#[wasm_bindgen]
impl RegistrationFinishReq {
    #[wasm_bindgen(getter)]
    pub fn private_key(&self) -> Vec<u8> {
        self.private_key.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn request(&self) -> Vec<u8> {
        self.request.clone()
    }
}

#[wasm_bindgen]
pub fn registration_finish_req(
    account: String,
    password: Vec<u8>,
    client_state: Vec<u8>,
    server_message: Vec<u8>,
) -> Result<RegistrationFinishReq, String> {
    match AuthClient::registration_finish_req(
        &OrdinaryAccount::Internal(account.as_str()),
        &password,
        &client_state,
        &server_message,
    ) {
        Ok((private_key, request)) => Ok(RegistrationFinishReq {
            private_key: private_key.to_vec(),
            request: request.to_vec(),
        }),
        Err(err) => Err(err.to_string()),
    }
}

#[wasm_bindgen]
pub fn decrypt_totp_mfa(
    response: Vec<u8>,
    private_key: Vec<u8>,
    app_name: String,
    account: String,
) -> Result<String, String> {
    let private_key: [u8; 32] = match private_key.try_into() {
        Ok(key) => key,
        Err(_) => return Err("private key is not 32 bytes".into()),
    };

    match AuthClient::decrypt_totp_mfa_to_qr_svg(
        &Bytes::from(response),
        private_key,
        app_name,
        account,
    ) {
        Ok((qr_code, recovery_codes, secret)) => {
            Ok(format!("{recovery_codes}__{qr_code}__{secret}"))
        }
        Err(err) => Err(err.to_string()),
    }
}

#[wasm_bindgen]
pub struct LoginStartReq {
    client_state: Vec<u8>,
    request: Vec<u8>,
}

#[wasm_bindgen]
impl LoginStartReq {
    #[wasm_bindgen(getter)]
    pub fn client_state(&self) -> Vec<u8> {
        self.client_state.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn request(&self) -> Vec<u8> {
        self.request.clone()
    }
}

#[wasm_bindgen]
pub fn login_start_req(account: String, password: Vec<u8>) -> Result<LoginStartReq, String> {
    match AuthClient::login_start_req(&OrdinaryAccount::Internal(account.as_str()), &password) {
        Ok((client_state, request)) => Ok(LoginStartReq {
            client_state,
            request: request.to_vec(),
        }),
        Err(err) => Err(err.to_string()),
    }
}

#[wasm_bindgen]
pub struct LoginFinishReq {
    session_key: Vec<u8>,
    request: Vec<u8>,
}

#[wasm_bindgen]
impl LoginFinishReq {
    #[wasm_bindgen(getter)]
    pub fn session_key(&self) -> Vec<u8> {
        self.session_key.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn request(&self) -> Vec<u8> {
        self.request.clone()
    }
}

#[wasm_bindgen]
pub fn login_finish_req(
    account: String,
    password: Vec<u8>,
    mfa_code: Vec<u8>,
    client_state: Vec<u8>,
    server_message: Vec<u8>,
    client_verifier: Vec<u8>,
) -> Result<LoginFinishReq, String> {
    match AuthClient::login_finish_req(
        &OrdinaryAccount::Internal(account.as_str()),
        &password,
        &mfa_code,
        &client_state,
        &server_message,
        Some(&client_verifier),
    ) {
        Ok((request, session_key)) => Ok(LoginFinishReq {
            session_key,
            request: request.to_vec(),
        }),
        Err(err) => Err(err.to_string()),
    }
}

#[wasm_bindgen]
pub fn decrypt_token(response: Vec<u8>, session_key: Vec<u8>) -> Result<Vec<u8>, String> {
    match AuthClient::decrypt_token(&Bytes::from(response), &session_key) {
        Ok(token) => Ok(token.to_vec()),
        Err(err) => Err(err.to_string()),
    }
}

#[wasm_bindgen]
pub fn extract_account_name_from_access_token(access_token: Vec<u8>) -> Result<String, String> {
    let claims = ordinary_auth::token::extract_hmac_no_check(&access_token)
        .map_err(|err| err.to_string())?;
    let claims_vec =
        ordinary_auth::token::extract_claims_vec(claims).map_err(|err| err.to_string())?;

    Ok(claims_vec.idx(0).as_vector().idx(2).as_str().to_string())
}

#[wasm_bindgen]
pub fn extract_app_domain_from_host_access_token(access_token: Vec<u8>) -> Result<String, String> {
    let claims = ordinary_auth::token::extract_hmac_no_check(&access_token)
        .map_err(|err| err.to_string())?;
    let claims_vec =
        ordinary_auth::token::extract_claims_vec(claims).map_err(|err| err.to_string())?;

    Ok(claims_vec.idx(1).as_str().to_string())
}

fn invoke_req_from_json_and_kind_str(
    json_str: &str,
    kind_str: &str,
) -> Result<Vec<u8>, Box<dyn Error>> {
    let kind: Kind = serde_json::from_str(kind_str)?;
    let value: serde_json::Value = serde_json::from_str(json_str)?;

    let mut builder = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
    let mut builder_vec = builder.start_vector();

    json_to_flexbuffer_vec(&kind, &value, &mut builder_vec)?;

    builder_vec.end_vector();

    Ok(builder.view().to_vec())
}

#[wasm_bindgen]
pub fn invoke_req(json_str: String, kind_str: String) -> Result<Vec<u8>, String> {
    match invoke_req_from_json_and_kind_str(&json_str, &kind_str) {
        Ok(val) => Ok(val),
        Err(err) => Err(err.to_string()),
    }
}

fn invoke_res_from_kind_str(kind_str: &str, payload: Vec<u8>) -> Result<String, Box<dyn Error>> {
    let kind: Kind = serde_json::from_str(kind_str)?;
    let root = flexbuffers::Reader::get_root(&payload[..])?;

    let json_res = flexbuffer_reader_to_json(&kind, &root)?;

    Ok(json_res.to_string())
}

#[wasm_bindgen]
pub fn invoke_res(kind_str: String, payload: Vec<u8>) -> Result<String, String> {
    match invoke_res_from_kind_str(&kind_str, payload) {
        Ok(val) => Ok(val),
        Err(err) => Err(err.to_string()),
    }
}
