// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import {BASE_ACCOUNTS_ROUTE, getSchema} from "../core";
import {hashAuthComponents, setRefreshToken, setTokenSigningKey} from "../../../../v1/js/auth";
import {getHeaders} from "../../../../v1/js/utils";



export async function register(
    account,
    password,
    domain,
    invite_token = null,
) {
    const schema = await getSchema();
    if (schema.auth.invite && !invite_token) throw new Error('invite token must be included');

    const [encoded_account, password_hash] = await hashAuthComponents(domain, account, password, schema.auth.client_hash);
    if (encoded_account.length > 255) throw new Error('encoded account cannot be longer than 255 bytes');

    const keypair = await crypto.subtle.generateKey(
        {
            name: 'X25519',
        },
        true,
        ["deriveKey"],
    );

    const pubKeyBytes = new Uint8Array(
        await crypto.subtle.exportKey("raw", keypair.publicKey),
    );

    const body = new Uint8Array([
        encoded_account.length,
        ...encoded_account,
        ...password_hash,
        ...pubKeyBytes,
    ]);

    const res = await fetch('/.ordinary/v1/accounts/registration/js', {
        method: 'POST',
        body,
        headers: {
            ...await getHeaders(BASE_ACCOUNTS_ROUTE, schema.auth.cookies_enabled),
            ...(invite_token ? {'authorization': invite_token} : {}),
        },
    });

    const res_bytes = await res.bytes();

    const ephemeralPubKey = await crypto.subtle.importKey(
        'raw',
        res_bytes.slice(0, 32),
        {
            name: 'X25519',
        },
        false,
        []
    );

    const nonce = res_bytes.slice(32, 44);
    const ciphertext = res_bytes.slice(44);

    const sharedSecret = await crypto.subtle.deriveKey(
        {
            name: 'X25519',
            public: ephemeralPubKey,
        },
        keypair.privateKey,
        {
            name: 'AES-GCM',
            length: 256,
        },
        false,
        ["decrypt"],
    );

    const decrypted = await crypto.subtle.decrypt(
        {name: 'AES-GCM', iv: nonce},
        sharedSecret,
        ciphertext,
    );

    const decoder = new TextDecoder();

    const [recovery_codes_str, mfa_svg] = decoder.decode(decrypted).split('__');
    const recovery_codes = recovery_codes_str.match(/.{1,11}/g);

    return [mfa_svg, recovery_codes];
}

export async function login(
    account,
    password,
    mfa_code,
    domain,
    get_cookies,
) {
    const [encoded_account, password_hash, mfa_hash] = await hashAuthComponents(domain, account, password, mfa_code, schema.auth.client_hash);
    if (encoded_account.length > 255) throw new Error('encoded account cannot be longer than 255 bytes');

    const schema = await getSchema();

    let body;

    if (schema.auth.cookies_enabled) {
        body = new Uint8Array([encoded_account.length, ...encoded_account, ...mfa_hash, ...password_hash]);
    } else {
        const keypair = await crypto.subtle.generateKey("Ed25519", true, ["sign", "verify"]);

        const pubKeyBytes = new Uint8Array(
            await crypto.subtle.exportKey("raw", keypair.publicKey),
        );

        const privateKeyBytes = new Uint8Array(
            await crypto.subtle.exportKey("pkcs8", keypair.privateKey),
        );

        setTokenSigningKey(privateKeyBytes);

        body = new Uint8Array([
            encoded_account.length,
            ...encoded_account,
            ...mfa_hash,
            ...password_hash,
            ...pubKeyBytes
        ]);
    }

    const res = await fetch('/.ordinary/v1/accounts/login/js', {
        method: 'POST',
        body,
        credentials: get_cookies ? 'include' : 'omit',
        headers: await getHeaders(BASE_ACCOUNTS_ROUTE,false, {cookies: get_cookies}),
    });

    const refresh_token = await res.bytes();

    setRefreshToken(refresh_token);

    return refresh_token;
}