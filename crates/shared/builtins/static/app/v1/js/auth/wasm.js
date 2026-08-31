// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

import {BASE_ACCOUNTS_ROUTE, getSchema} from "../core";
import * as shared from "../../../../v1/js/auth/wasm";

export async function register(
    account,
    password,
    domain,
    invite_token = null,
) {
    const schema = await getSchema();
    return shared.register(account, password, domain, schema.auth.invite, schema.auth.client_hash, BASE_ACCOUNTS_ROUTE, "/.ordinary/v1/wasm", invite_token)
}

export async function login(
    account,
    password,
    mfa_code,
    domain,
) {
    const schema = await getSchema();
    return shared.login(account, password, mfa_code, domain, schema.auth.client_hash, BASE_ACCOUNTS_ROUTE, "/.ordinary/v1/wasm");
}