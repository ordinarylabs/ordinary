export async function getFlags() {

}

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
    const password_hash = await hash(app_name, username, password);

    const res = await fetch('/register', {
        method: 'PUT',
        body: JSON.stringify({
            username,
            password: [...password_hash],
        }),
    });

    // ?? this should be X25519 DH and AES-GCM'd in JS
    const mfa_qr_code = await res.text();

    return mfa_qr_code;
}

export async function login(
    username,
    password,
    mfa_code,
    app_name,
) {
    const password_hash = await hash(app_name, username, password);

    const res = await fetch('/login', {
        method: 'PUT',
        body: JSON.stringify({
            username,
            password: [...password_hash],
            mfa_code,
        }),
    });

    const refresh_token = await res.text();

    localStorage.setItem('ORDINARY_REFRESH_TOKEN_B64', refresh_token);
    return refresh_token;
}

export async function getAccessB64() {
    // todo: access tokens should be stored per-subdomain.
    const access_token = localStorage.getItem('ORDINARY_ACCESS_TOKEN_B64');

    if (!access_token) {
        const refresh_token = localStorage.getItem('ORDINARY_REFRESH_TOKEN_B64');

        // todo: check for expiration

        if (!refresh_token) {
            // !! needs to log in
        }

        const access_res = await fetch('/access_get', {
            method: 'POST',
            body: refresh_token,
        });

        const token = await access_res.text();
        localStorage.setItem('ORDINARY_ACCESS_TOKEN_B64', token);

        return token;
    } else {
        // todo: check access token for expiration

        return access_token;
    }
}

export async function invokeAction() {

}