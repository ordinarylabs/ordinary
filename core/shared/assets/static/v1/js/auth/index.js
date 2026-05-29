// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

import {base64decode, base64encode} from "../utils";
import {getHeaders, getSchema} from "../core";
import {login as login_js, register as register_js} from "./js";
import {login as login_wasm, register as register_wasm} from "./wasm";

const REFRESH_TOKEN = 'ORDINARY_REFRESH_TOKEN';
const ACCESS_TOKEN = 'ORDINARY_ACCESS_TOKEN';

const TOKEN_SIGNING_KEY = 'ORDINARY_TOKEN_SIGNING_KEY';
const DEFAULT_CLIENT_EXP_S = 3;

export function setTokenSigningKey(key) {
    const encoded = base64encode(key);
    localStorage.setItem(TOKEN_SIGNING_KEY, encoded);

    localStorage.removeItem(REFRESH_TOKEN);
    localStorage.removeItem(ACCESS_TOKEN);
}

export function setRefreshToken(token) {
    const encoded = base64encode(token);
    localStorage.setItem(REFRESH_TOKEN, encoded);
    localStorage.removeItem(ACCESS_TOKEN);
}

export async function getAccess(withCookies) {
    const encoded = localStorage.getItem(ACCESS_TOKEN);

    let access_token;

    if (!encoded) {
        access_token = await refetchAccess(withCookies);
    } else {
        access_token = base64decode(encoded);
        const exp = new DataView(access_token.buffer).getBigUint64(0, false);

        if (exp < Math.round(new Date().getTime() / 1000)) {
            access_token = await refetchAccess(withCookies);
        }
    }

    return await trySigningToken(access_token);
}

async function refetchAccess(withCookies) {
    const encoded = localStorage.getItem(REFRESH_TOKEN);

    if (!encoded) {
        throw new Error('not logged in.');
    }

    const refresh_token = base64decode(encoded);
    const exp = new DataView(refresh_token.buffer).getBigUint64(0, false);

    if (exp < Math.round(new Date().getTime() / 1000)) {
        localStorage.removeItem(REFRESH_TOKEN);
        localStorage.removeItem(ACCESS_TOKEN);

        throw new Error('refresh token expired.');
    }

    const signed_token = await trySigningToken(refresh_token);

    let access_res;

    const schema = await getSchema();

    if (withCookies && schema.auth.cookies_enabled) {
        access_res = await fetch('/.ordinary/v1/accounts/access/cookies', {
            credentials: 'include',
            headers: {...await getHeaders(), authorization: `Bearer ${base64encode(signed_token)}`},
        });
    } else {
        access_res = await fetch('/.ordinary/v1/accounts/access', {
            headers: {...await getHeaders(), authorization: `Bearer ${base64encode(signed_token)}`},
        });
    }

    const token = await access_res.bytes();
    setAccess(token);

    return token;
}

function setAccess(token) {
    const encoded = base64encode(token);
    localStorage.setItem(ACCESS_TOKEN, encoded);
}

async function trySigningToken(token) {
    const encoded = localStorage.getItem(TOKEN_SIGNING_KEY);

    if (!encoded) return token;

    const exp = new ArrayBuffer(8);
    const buf = new DataView(exp);

    // todo: make the client exp settable in config
    buf.setBigUint64(0, BigInt(Math.floor(Date.now() / 1000) + DEFAULT_CLIENT_EXP_S), false);

    const withExp = new Uint8Array([...token, ...new Uint8Array(exp)]);
    const decoded = base64decode(encoded);

    const signingKey = await crypto.subtle.importKey(
        'pkcs8',
        decoded,
        {
            name: 'Ed25519'
        },
        false,
        ['sign']
    );

    const signature = await crypto.subtle.sign("Ed25519", signingKey, withExp);
    return new Uint8Array([...withExp, ...new Uint8Array(signature)]);
}

const js = { register: register_js, login: login_js };
const wasm = { register: register_wasm, login: login_wasm };

export const auth = { js, wasm };