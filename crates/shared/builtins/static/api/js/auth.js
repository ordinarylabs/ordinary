// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import * as shared from "../../v1/js/auth/wasm";

const BASE_ACCOUNTS_ROUTE = "/v1/accounts"

async function register(
    account,
    password,
    domain,
    invite_token,
) {
    return shared.register(account, password, domain, true, 'Sha256', BASE_ACCOUNTS_ROUTE, "/client.wasm", invite_token)
}

async function login(
    account,
    password,
    mfa_code,
    domain,
) {
    return shared.login(account, password, mfa_code, domain, 'Sha256', BASE_ACCOUNTS_ROUTE, "/client.wasm");
}

export const auth = {
    login,
    register,
};