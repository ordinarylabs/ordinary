// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import { getHeaders, wasmInit, wrappedFetch } from "../utils";
import {
  decrypt_token,
  decrypt_totp_mfa,
  login_finish_req,
  login_start_req,
  registration_finish_req,
  registration_start_req,
  extract_account_name_from_access_token as wasm_extract_account_name_from_access_token,
  extract_app_domain_from_host_access_token as wasm_extract_app_domain_from_host_access_token,
} from "../../wasm/client";
import {
  hashAuthComponents,
  setRefreshToken,
  setTokenSigningKey,
} from "./index";
import type { ALG } from "./index";

export async function register(
  account: string,
  password: string,
  domain: string,
  needs_invite: boolean,
  client_hash: keyof typeof ALG,
  accounts_route: string,
  wasm_path: string,
  invite_token: string | null = null,
) {
  if (needs_invite && !invite_token)
    throw new Error("invite token must be included");

  await wasmInit(wasm_path);

  const [, password_hash] = await hashAuthComponents(
    client_hash,
    domain,
    account,
    password,
  );
  const start_req = registration_start_req(account, password_hash);

  const start_res = await wrappedFetch(`${accounts_route}/registration/start`, {
    method: "POST",
    body: start_req.request as Uint8Array<ArrayBuffer>,
    headers: {
      ...(await getHeaders(accounts_route, false, { cookies: false })),
      ...(invite_token ? { authorization: `Bearer ${invite_token}` } : {}),
    },
  });
  const server_message = await start_res.bytes();

  const finish_req = registration_finish_req(
    account,
    password_hash,
    start_req.client_state,
    server_message,
  );

  const finish_res = await wrappedFetch(
    `${accounts_route}/registration/finish`,
    {
      method: "POST",
      body: finish_req.request as Uint8Array<ArrayBuffer>,
      headers: await getHeaders(accounts_route, false, { cookies: false }),
    },
  );
  const encrypted_totp_mfa = await finish_res.bytes();

  const decrypted = decrypt_totp_mfa(
    encrypted_totp_mfa,
    finish_req.private_key,
    domain,
    account,
  );

  const [recovery_codes_str, mfa_svg, secret_string] = decrypted.split("__");
  const recovery_codes = recovery_codes_str.match(/.{1,11}/g);

  return [mfa_svg, recovery_codes, secret_string] as const;
}

export async function login(
  account: string,
  password: string,
  mfa_code: string,
  domain: string,
  client_hash: keyof typeof ALG,
  accounts_route: string,
  wasm_path: string,
  verifying_key: Uint8Array<ArrayBuffer> | null = null,
) {
  await wasmInit(wasm_path);

  const [, password_hash, mfa_hash] = await hashAuthComponents(
    client_hash,
    domain,
    account,
    password,
    mfa_code,
  );
  const start_req = login_start_req(account, password_hash);

  const start_res = await wrappedFetch(`${accounts_route}/login/start`, {
    method: "POST",
    body: start_req.request as Uint8Array<ArrayBuffer>,
    headers: await getHeaders(accounts_route, false, { cookies: false }),
  });
  const server_message = await start_res.bytes();

  let verifyingKeyBytes: Uint8Array<ArrayBuffer>;

  if (verifying_key) {
    verifyingKeyBytes = verifying_key;
  } else {
    const keypair = await crypto.subtle.generateKey({ name: "Ed25519" }, true, [
      "sign",
      "verify",
    ]);

    verifyingKeyBytes = new Uint8Array(
      await crypto.subtle.exportKey("raw", keypair.publicKey),
    );

    const signingKeyBytes = new Uint8Array(
      await crypto.subtle.exportKey("pkcs8", keypair.privateKey),
    );

    setTokenSigningKey(signingKeyBytes);
  }

  const finish_req = login_finish_req(
    account,
    password_hash,
    mfa_hash,
    start_req.client_state,
    server_message,
    verifyingKeyBytes,
  );

  const finish_res = await wrappedFetch(`${accounts_route}/login/finish`, {
    method: "POST",
    body: finish_req.request as Uint8Array<ArrayBuffer>,
    credentials: "omit",
    headers: await getHeaders(accounts_route, false, { cookies: false }),
  });
  const encrypted_token = await finish_res.bytes();

  const refresh_token = decrypt_token(
    encrypted_token,
    finish_req.session_key,
  ) as Uint8Array<ArrayBuffer>;

  if (!verifying_key) {
    setRefreshToken(refresh_token);
  }

  return refresh_token;
}

export async function extract_account_name_from_access_token(
  wasm_path: string,
  access_token: Uint8Array<ArrayBuffer>,
) {
  await wasmInit(wasm_path);

  return wasm_extract_account_name_from_access_token(access_token);
}

export async function extract_app_domain_from_host_access_token(
  wasm_path: string,
  access_token: Uint8Array<ArrayBuffer>,
) {
  await wasmInit(wasm_path);

  return wasm_extract_app_domain_from_host_access_token(access_token);
}
