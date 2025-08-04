import { getAccess, OAT, ORT } from '/assets/{{ version }}/js/core.js';

async function hash(
    app_name,
    account,
    password,
) {
    const txt_encoder = new TextEncoder();

    const encoded_app_name = txt_encoder.encode(app_name);
    const encoded_account = txt_encoder.encode(account);
    const encoded_password = txt_encoder.encode(password);

    const all = new Uint8Array([...encoded_app_name, ...encoded_account, ...encoded_password]);

    // todo: make the hashing algo configurable
    const hash = await window.crypto.subtle.digest('SHA-256', all);

    return [encoded_account, new Uint8Array(hash)];
}

export async function register(
    account,
    password,
    app_name,
) {
    const [encoded_account, password_hash] = await hash(app_name, account, password);
    if (encoded_account.length > 255) throw new Error('encoded account cannot be longer than 255 bytes');

    const body = new Uint8Array([encoded_account.length, ...encoded_account, ...password_hash]);

    const res = await fetch('/register', {
        method: 'PUT',
        body,
        headers: {
            'request-id': crypto.randomUUID(),
        },
    });

    // ?? this should be X25519 DH and AES-GCM'd in JS
    const mfa_qr_code = await res.text();

    return mfa_qr_code;
}

export async function login(
    account,
    password,
    mfa_code,
    app_name,
    get_cookies,
) {
    const [encoded_account, password_hash] = await hash(app_name, account, password);
    if (encoded_account.length > 255) throw new Error('encoded account cannot be longer than 255 bytes');

    const txt_encoder = new TextEncoder();
    const encoded_mfa = txt_encoder.encode(mfa_code);

    const body = new Uint8Array([encoded_account.length, ...encoded_account, ...encoded_mfa, ...password_hash]);

    const res = await fetch('/login', {
        method: 'PUT',
        body,
        credentials: get_cookies ? 'include' : 'omit',
        headers: {
            'request-id': crypto.randomUUID(),
        },
    });

    // ?? this should be X25519 DH and AES-GCM'd in JS as an added layer over tls
    const refresh_token = await res.bytes();

    localStorage.setItem(ORT, JSON.stringify([...refresh_token]));
    localStorage.removeItem(OAT);

    return refresh_token;
}

export async function getAccessB64(getCookies) {
    const token = await getAccess(null, getCookies);

    const base64Token = (await new Promise((resolve) => {
        const reader = new FileReader();
        reader.onload = () => resolve(reader.result);

        reader.readAsDataURL(new Blob([token]));
    })).split('base64,')[1];

    return base64Token;
}
