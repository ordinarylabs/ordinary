// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

import {BASE_ACCOUNTS_ROUTE, getSchema} from "./core";
import {invoke_req, invoke_res} from "../../../v1/wasm/client";
import {getHeaders, wasmInit, tryCompress} from "../../../v1/js/utils";

export async function json(
    method,
    path,
    authorization = false,
    object = null,
) {
    const schema = getSchema();

    if (object && method !== 'GET') {
        const {body, headers} = await tryCompress(
            JSON.stringify(object),
            'application/json'
        );

        return fetch(path, {
            method,
            body,
            headers: {
                ...headers,
                ...(await getHeaders(BASE_ACCOUNTS_ROUTE, schema.auth.cookies_enabled, {authorization})),
            },
            credentials: 'omit',
        })
    } else {
        return fetch(path, {
            method,
            headers: {
                ...(await getHeaders(BASE_ACCOUNTS_ROUTE, schema.auth.cookies_enabled, {authorization})),
            },
            credentials: 'omit',
        })
    }
}

export async function invoke(actionId, payload) {
    await wasmInit("/.ordinary/v1/wasm");

    const schema = await getSchema();

    for (let i = 0; i < schema.actions.length; i += 1) {
        const action = schema.actions[i];

        if ((action.name === actionId || action.idx === actionId) && action.triggered_by.includes("Ordinary")) {
            const req = invoke_req(
                JSON.stringify(payload),
                JSON.stringify(action.accepts),
            );

            const send = await tryCompress(req, 'application/octet-stream');

            const res = await fetch(`/.ordinary/v1/action/invoke/${action.idx}`, {
                method: 'POST',
                body: send.body,
                headers: {
                    ...(await getHeaders(BASE_ACCOUNTS_ROUTE, schema.auth.cookies_enabled, {cookies: false, authorization: action.protected})),
                    ...send.headers,
                },
            });

            const res_bytes = await res.bytes();

            const res_json = invoke_res(JSON.stringify(action.returns), res_bytes);
            return JSON.parse(res_json);
        }
    }
}