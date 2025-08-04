import { getReflection, getAccess, OAT, ORT, ALG } from '/assets/{{ version }}/js/core.js';

async function hash(
    app_name,
    account,
    password,
) {
    const encoder = new TextEncoder();

    const encoded_app_name = encoder.encode(app_name);
    const encoded_account = encoder.encode(account);
    const encoded_password = encoder.encode(password);

    const all = new Uint8Array([...encoded_app_name, ...encoded_account, ...encoded_password]);

    const reflection = await getReflection();

    const alg = ALG[reflection.auth.password.client_hash]
    const hash = await window.crypto.subtle.digest(alg, all);

    return new Uint8Array(hash)
}

export async function register(
    account,
    password,
    app_name,
) {
    const password_hash = await hash(app_name, account, password);

    const start_req = registration_start_req(account, password_hash);

    const req_id = crypto.randomUUID();

    const start_res = await fetch('/registration_start', {
        method: 'PUT',
        body: start_req.request,
        headers: {
            'request-id': req_id,
        },
    });
    const server_message = await start_res.bytes();

    const finish_req = registration_finish_req(
        account, password_hash, start_req.client_state, server_message
    );

    const finish_res = await fetch('/registration_finish', {
        method: 'PUT',
        body: finish_req.request,
        headers: {
            'request-id': req_id,
        },
    });
    const encrypted_totp_mfa = await finish_res.bytes();

    const mfa_qr_code = decrypt_totp_mfa(encrypted_totp_mfa, finish_req.private_key, app_name, account);

    return mfa_qr_code;
}

export async function login(
    account,
    password,
    mfa_code,
    app_name,
    get_cookies,
) {
    const password_hash = await hash(app_name, account, password);

    const start_req = login_start_req(account, password_hash);

    const req_id = crypto.randomUUID();

    const start_res = await fetch('/login_start', {
        method: 'PUT',
        body: start_req.request,
        headers: {
            'request-id': req_id,
        },
    });
    const server_message = await start_res.bytes();

    const finish_req = login_finish_req(
        account, password_hash, mfa_code, start_req.client_state, server_message
    );

    const finish_res = await fetch('/login_finish', {
        method: 'PUT',
        body: finish_req.request,
        credentials: get_cookies ? 'include' : 'omit',
        headers: {
            'request-id': req_id,
        },
    });
    const encrypted_token = await finish_res.bytes();

    const refresh_token = decrypt_token(encrypted_token, finish_req.session_key);

    localStorage.setItem(ORT, JSON.stringify([...refresh_token]));
    localStorage.removeItem(OAT);

    return refresh_token;
}

export async function invoke(actionId, payload, compress) {
    const reflection = await getReflection();

    for (let i = 0; i < reflection.actions.length; i += 1) {
        const action = reflection.actions[i];

        if ((action.name == actionId || action.idx == actionId) && action.triggered_by.includes("Ordinary")) {
            const req_id = crypto.randomUUID();

            let req = invoke_req(
                action.idx,
                JSON.stringify(payload),
                JSON.stringify(action.accepts),
                action.protected ? await getAccess(false) : new Uint8Array(),
            );

            let includeCompressionHeader = false;

            if (compress) {
                const stream = new Blob([req], { type: 'application/octet-stream' }).stream();

                const compressed = await (new Response(stream.pipeThrough(
                    new CompressionStream(compress),
                ))).bytes();

                if (compressed.length < req.length) {
                    includeCompressionHeader = true;
                    req = compressed;
                }
            }

            const res = await fetch('/invoke', {
                method: 'PUT',
                body: req,
                headers: {
                    'request-id': req_id,
                    ...(compress && includeCompressionHeader ? { 'content-encoding': compress } : {}),
                },
            });

            const res_bytes = await res.bytes();

            const res_json = invoke_res(JSON.stringify(action.returns), res_bytes);
            return JSON.parse(res_json);
        }
    }
}
