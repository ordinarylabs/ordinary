export async function getFlags() {

}

// todo: send this down to the WASM
async function hash(
    app_name,
    username,
    password,
) {
    const encoder = new TextEncoder();

    const encoded_app_name = encoder.encode(app_name);
    const encoded_username = encoder.encode(username);
    const encoded_password = encoder.encode(password);

    const all = new Uint8Array([...encoded_app_name, ...encoded_username, ...encoded_password]);

    // todo: make the hashing algo configurable
    const hash = await window.crypto.subtle.digest('SHA-256', all);

    return new Uint8Array(hash)
}

export async function register(
    username,
    password,
    app_name,
) {
    if (username.length > 255) throw new Error('username cannot be longer than 255');

    const password_hash = await hash(app_name, username, password);

    const start_req = registration_start_req(username, password_hash);

    const start_res = await fetch('/registration_start', {
        method: 'PUT',
        body: start_req.request,
    });
    const server_message = await start_res.bytes();

    const finish_req = registration_finish_req(
        username, password_hash, start_req.client_state, server_message
    );

    const finish_res = await fetch('/registration_finish', {
        method: 'PUT',
        body: finish_req.request,
    });
    const encrypted_totp_mfa = await finish_res.bytes();

    const mfa_qr_code = decrypt_totp_mfa(encrypted_totp_mfa, finish_req.private_key, app_name, username);

    return mfa_qr_code;
}

export async function login(
    username,
    password,
    mfa_code,
    app_name,
) {
    if (username.length > 255) throw new Error('username cannot be longer than 255');

    const password_hash = await hash(app_name, username, password);

    const start_req = login_start_req(username, password_hash);

    const start_res = await fetch('/login_start', {
        method: 'PUT',
        body: start_req.request,
    });
    const server_message = await start_res.bytes();

    const finish_req = login_finish_req(
        username, password_hash, mfa_code, start_req.client_state, server_message
    );

    const finish_res = await fetch('/login_finish', {
        method: 'PUT',
        body: finish_req.request,
    });
    const encrypted_token = await finish_res.bytes();

    const refresh_token = decrypt_token(encrypted_token, finish_req.session_key);
    localStorage.setItem('ORDINARY_REFRESH_TOKEN', JSON.stringify([...refresh_token]));

    return refresh_token;
}

export async function getAccess() {
    // todo: access tokens should be stored per-subdomain
    const access_token = localStorage.getItem('ORDINARY_ACCESS_TOKEN');

    if (!access_token) {
        const refresh_token = localStorage.getItem('ORDINARY_REFRESH_TOKEN');

        // todo: check refresh token for expiration

        if (!refresh_token) {
            // !! needs to log in
        }

        const refresh_token_bytes = new Uint8Array(JSON.parse(refresh_token));
        const get_req = access_get_req(refresh_token_bytes);

        const access_res = await fetch('/access_get', {
            method: 'PUT',
            body: get_req,
        });

        const token = await access_res.bytes();
        localStorage.setItem('ORDINARY_ACCESS_TOKEN', JSON.stringify([...token]));

        return token;
    } else {
        // todo: check access token for expiration

        return new Uint8Array(JSON.parse(access_token));
    }
}


export async function invokeAction() {

}
