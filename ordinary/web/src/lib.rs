use bytes::Bytes;
use cbwaw::AuthClient;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct RegistrationStartResult {
    client_state: Vec<u8>,
    request: Vec<u8>,
}

#[wasm_bindgen]
impl RegistrationStartResult {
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
    username: String,
    password: String,
) -> Result<RegistrationStartResult, String> {
    match AuthClient::registration_start_req(username.as_bytes(), password.as_bytes()) {
        Ok((client_state, request)) => Ok(RegistrationStartResult {
            client_state,
            request: request.to_vec(),
        }),
        Err(err) => Err(err.to_string()),
    }
}

#[wasm_bindgen]
pub struct RegistrationFinishResult {
    private_key: Vec<u8>,
    request: Vec<u8>,
}

#[wasm_bindgen]
impl RegistrationFinishResult {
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
    username: String,
    password: String,
    client_state: Vec<u8>,
    server_message: Vec<u8>,
) -> Result<RegistrationFinishResult, String> {
    match AuthClient::registration_finish_req(
        username.as_bytes(),
        password.as_bytes(),
        &client_state,
        &server_message,
    ) {
        Ok((private_key, request)) => Ok(RegistrationFinishResult {
            private_key: private_key.to_vec(),
            request: request.to_vec(),
        }),
        Err(err) => Err(err.to_string()),
    }
}

#[wasm_bindgen]
pub struct DecryptTotpMfaResult {
    mfa_code: String,
    qr_code: String,
}

#[wasm_bindgen]
impl DecryptTotpMfaResult {
    #[wasm_bindgen(getter)]
    pub fn mfa_code(&self) -> String {
        self.mfa_code.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn qr_code(&self) -> String {
        self.qr_code.clone()
    }
}

#[wasm_bindgen]
pub fn decrypt_totp_mfa(
    response: Vec<u8>,
    private_key: Vec<u8>,
    app_name: String,
    username: String,
) -> Result<DecryptTotpMfaResult, String> {
    let private_key: [u8; 32] = match private_key.try_into() {
        Ok(key) => key,
        Err(_) => return Err("private key is not 32 bytes".into()),
    };

    match AuthClient::decrypt_totp_mfa(Bytes::from(response), private_key, app_name, username) {
        Ok((mfa_code, qr_code)) => Ok(DecryptTotpMfaResult { mfa_code, qr_code }),
        Err(err) => Err(err.to_string()),
    }
}

#[wasm_bindgen]
pub struct LoginStartResult {
    client_state: Vec<u8>,
    request: Vec<u8>,
}

#[wasm_bindgen]
impl LoginStartResult {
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
pub fn login_start_req(username: String, password: String) -> Result<LoginStartResult, String> {
    match AuthClient::login_start_req(username.as_bytes(), password.as_bytes()) {
        Ok((client_state, request)) => Ok(LoginStartResult {
            client_state,
            request: request.to_vec(),
        }),
        Err(err) => Err(err.to_string()),
    }
}

#[wasm_bindgen]
pub struct LoginFinishResult {
    session_key: Vec<u8>,
    request: Vec<u8>,
}

#[wasm_bindgen]
impl LoginFinishResult {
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
    username: String,
    password: String,
    mfa_code: String,
    client_state: Vec<u8>,
    server_message: Vec<u8>,
) -> Result<LoginFinishResult, String> {
    match AuthClient::login_finish_req(
        username.as_bytes(),
        password.as_bytes(),
        mfa_code,
        &client_state,
        &server_message,
    ) {
        Ok((request, session_key)) => Ok(LoginFinishResult {
            session_key,
            request: request.to_vec(),
        }),
        Err(err) => Err(err.to_string()),
    }
}

#[wasm_bindgen]
pub fn decrypt_token(response: Vec<u8>, session_key: Vec<u8>) -> Result<Vec<u8>, String> {
    match AuthClient::decrypt_token(Bytes::from(response), &session_key) {
        Ok(token) => Ok(token.to_vec()),
        Err(err) => Err(err.to_string()),
    }
}
