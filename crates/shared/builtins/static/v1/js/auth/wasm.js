// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import {getHeaders, wasmInit} from "../utils";
import {
    decrypt_token,
    decrypt_totp_mfa,
    login_finish_req,
    login_start_req,
    registration_finish_req,
    registration_start_req
} from "../../wasm/client";
export async function register(
    account,
    password,
    domain,
    needs_invite,
    client_hash,
    accounts_route,
    wasm_path,
    invite_token = null,
) {
    if (needs_invite && !invite_token) throw new Error('invite token must be included');

    await wasmInit(wasm_path);

    const password_hash = await hashAuthComponents(domain, account, password, client_hash);
    const start_req = registration_start_req(
        account,
        password_hash[1],
    );

    const start_res = await fetch(`${accounts_route}/registration/start`, {
        method: 'POST',
        body: start_req.request,
        headers: {
            ...await getHeaders(false,{cookies: false}),
            ...(invite_token ? {'authorization': invite_token} : {}),
        },
    });
    const server_message = await start_res.bytes();

    const finish_req = registration_finish_req(
        account, password_hash[0], start_req.client_state, server_message
    );

    const finish_res = await fetch(`${accounts_route}/registration/finish`, {
        method: 'POST',
        body: finish_req.request,
        headers: await getHeaders(false,{cookies: false}),
    });
    const encrypted_totp_mfa = await finish_res.bytes();

    const decrypted = decrypt_totp_mfa(encrypted_totp_mfa, finish_req.private_key, domain, account);

    const [recovery_codes_str, mfa_svg] = decrypted.split('__');
    const recovery_codes = recovery_codes_str.match(/.{1,11}/g);

    return [mfa_svg, recovery_codes];
}

import {hashAuthComponents, setRefreshToken, setTokenSigningKey} from "./index";

export async function login(
    account,
    password,
    mfa_code,
    domain,
    client_hash,
    accounts_route,
    wasm_path,
) {
    await wasmInit(wasm_path);

    const [_, password_hash, mfa_hash] = await hashAuthComponents(domain, account, password, mfa_code, client_hash);
    const start_req = login_start_req(account, password_hash);

    const start_res = await fetch(`${accounts_route}/login/start`, {
        method: 'POST',
        body: start_req.request,
        headers: await getHeaders(false,{cookies: false}),
    });
    const server_message = await start_res.bytes();

    const keypair = await crypto.subtle.generateKey({name: "Ed25519"}, true, ["sign", "verify"]);

    const pubKeyBytes = new Uint8Array(
        await crypto.subtle.exportKey("raw", keypair.publicKey),
    );

    const privateKeyBytes = new Uint8Array(
        await crypto.subtle.exportKey("pkcs8", keypair.privateKey),
    );

    setTokenSigningKey(privateKeyBytes);

    const finish_req = login_finish_req(
        account, password_hash, mfa_hash, start_req.client_state, server_message, pubKeyBytes
    );

    const finish_res = await fetch(`${accounts_route}/login/finish`, {
        method: 'POST',
        body: finish_req.request,
        credentials: 'omit',
        headers: await getHeaders(false,{cookies: false}),
    });
    const encrypted_token = await finish_res.bytes();

    const refresh_token = decrypt_token(encrypted_token, finish_req.session_key);

    setRefreshToken(refresh_token);
}