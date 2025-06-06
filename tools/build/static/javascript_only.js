export async function getFlags() {

}

async function hash(
    app_name,
    username,
    password,
) {
    const txt_encoder = new TextEncoder();

    const encoded_app_name = txt_encoder.encode(app_name);
    const encoded_username = txt_encoder.encode(username);
    const encoded_password = txt_encoder.encode(password);

    const all = new Uint8Array([...encoded_app_name, ...encoded_username, ...encoded_password]);

    // todo: make the hashing algo configurable
    const hash = await window.crypto.subtle.digest('SHA-256', all);

    return [encoded_username, new Uint8Array(hash)];
}

export async function register(
    username,
    password,
    app_name,
) {
    const [encoded_username, password_hash] = await hash(app_name, username, password);
    if (encoded_username.length > 255) throw new Error('encoded username cannot be longer than 255 bytes');

    const body = new Uint8Array([encoded_username.length, ...encoded_username, ...password_hash]);

    const res = await fetch('/register', {
        method: 'PUT',
        body,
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
    const [encoded_username, password_hash] = await hash(app_name, username, password);
    if (encoded_username.length > 255) throw new Error('encoded username cannot be longer than 255 bytes');

    const txt_encoder = new TextEncoder();
    const encoded_mfa = txt_encoder.encode(mfa_code);

    const body = new Uint8Array([encoded_username.length, ...encoded_username, ...encoded_mfa, ...password_hash]);

    const res = await fetch('/login', {
        method: 'PUT',
        body,
    });

    // ?? this should be X25519 DH and AES-GCM'd in JS
    const refresh_token = await res.bytes();

    localStorage.setItem('ORDINARY_REFRESH_TOKEN', JSON.stringify([...refresh_token]));
    return refresh_token;
}

export async function getAccessB64() {
    // todo: access tokens should be stored per-subdomain.
    const access_token = localStorage.getItem('ORDINARY_ACCESS_TOKEN');

    if (!access_token) {
        const refresh_token = localStorage.getItem('ORDINARY_REFRESH_TOKEN');

        // todo: check for expiration

        if (!refresh_token) {
            // !! needs to log in
        }

        const refresh_token_bytes = new Uint8Array(JSON.parse(refresh_token));

        const access_res = await fetch('/access_get', {
            method: 'PUT',
            body: refresh_token_bytes,
        });

        const token = await access_res.text();
        localStorage.setItem('ORDINARY_ACCESS_TOKEN', token);

        return token;
    } else {
        // todo: check access token for expiration

        return access_token;
    }
}

export async function invokeAction() {

}