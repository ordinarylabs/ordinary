// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import { base64decode, base64encode, getHeaders } from "../utils";

const REFRESH_TOKEN = "ORDINARY_REFRESH_TOKEN";
const ACCESS_TOKEN = "ORDINARY_ACCESS_TOKEN";

const TOKEN_SIGNING_KEY = "ORDINARY_TOKEN_SIGNING_KEY";
const DEFAULT_CLIENT_EXP_S = 3;

export const ALG = {
  // 'Sha512': 'SHA-512',
  // 'Sha384': 'SHA-384',
  Sha256: "SHA-256",
} as const;

export async function logout(
  baseRoute: string,
  withCookies: boolean,
  cookies_enabled: boolean,
) {
  localStorage.removeItem(REFRESH_TOKEN);
  localStorage.removeItem(ACCESS_TOKEN);
  localStorage.removeItem(TOKEN_SIGNING_KEY);

  if (withCookies && cookies_enabled) {
    await fetch(`${baseRoute}/logout/cookies`, {
      method: "POST",
      credentials: "include",
      headers: {
        ...(await getHeaders(baseRoute, cookies_enabled)),
      },
    });
  } else {
    await fetch(`${baseRoute}/logout`, {
      method: "POST",
      headers: {
        ...(await getHeaders(baseRoute, cookies_enabled)),
      },
    });
  }
}

export async function hashAuthComponents(
  client_hash: keyof typeof ALG,
  domain: string,
  account: string,
  password: string,
  mfa_code: string | null = null,
) {
  const txt_encoder = new TextEncoder();

  const encoded_domain = txt_encoder.encode(domain);
  const encoded_account = txt_encoder.encode(account);
  const encoded_password = txt_encoder.encode(password);

  const all = new Uint8Array([
    ...encoded_domain,
    ...encoded_account,
    ...encoded_password,
  ]);

  const alg = ALG[client_hash];
  const password_hash = await crypto.subtle.digest(alg, all);

  if (mfa_code) {
    const encoded_mfa_code = txt_encoder.encode(mfa_code);
    const mfa_all = new Uint8Array([
      ...encoded_domain,
      ...encoded_account,
      ...encoded_mfa_code,
    ]);

    const mfa_hash = await crypto.subtle.digest(alg, mfa_all);

    return [
      encoded_account,
      new Uint8Array(password_hash),
      new Uint8Array(mfa_hash),
    ];
  } else {
    return [encoded_account, new Uint8Array(password_hash)];
  }
}

export function setTokenSigningKey(key: Uint8Array<ArrayBuffer>) {
  const encoded = base64encode(key);
  localStorage.setItem(TOKEN_SIGNING_KEY, encoded);

  localStorage.removeItem(REFRESH_TOKEN);
  localStorage.removeItem(ACCESS_TOKEN);
}

export function setRefreshToken(token: Uint8Array<ArrayBuffer>) {
  const encoded = base64encode(token);
  localStorage.setItem(REFRESH_TOKEN, encoded);
  localStorage.removeItem(ACCESS_TOKEN);
}

export async function getAccess(
  baseRoute: string,
  withCookies: boolean,
  cookies_enabled: boolean,
) {
  const encoded = localStorage.getItem(ACCESS_TOKEN);

  let access_token;

  if (!encoded) {
    access_token = await refetchAccess(baseRoute, withCookies, cookies_enabled);
  } else {
    access_token = base64decode(encoded);
    const exp = new DataView(access_token.buffer).getBigUint64(0, false);

    if (exp < Math.round(new Date().getTime() / 1000)) {
      access_token = await refetchAccess(
        baseRoute,
        withCookies,
        cookies_enabled,
      );
    }
  }

  return await trySigningToken(access_token);
}

async function refetchAccess(
  baseRoute: string,
  withCookies: boolean,
  cookies_enabled: boolean,
) {
  const encoded = localStorage.getItem(REFRESH_TOKEN);

  if (!encoded) {
    throw new Error("not logged in.");
  }

  const refresh_token = base64decode(encoded);
  const exp = new DataView(refresh_token.buffer).getBigUint64(0, false);

  if (exp < Math.round(new Date().getTime() / 1000)) {
    localStorage.removeItem(REFRESH_TOKEN);
    localStorage.removeItem(ACCESS_TOKEN);

    throw new Error("refresh token expired.");
  }

  const signed_token = await trySigningToken(refresh_token);

  let access_res;

  if (withCookies && cookies_enabled) {
    access_res = await fetch(`${baseRoute}/access/cookies`, {
      credentials: "include",
      headers: {
        ...(await getHeaders(baseRoute, cookies_enabled)),
        authorization: `Bearer ${base64encode(signed_token)}`,
      },
    });
  } else {
    access_res = await fetch(`${baseRoute}/access`, {
      headers: {
        ...(await getHeaders(baseRoute, cookies_enabled)),
        authorization: `Bearer ${base64encode(signed_token)}`,
      },
    });
  }

  const token = await access_res.bytes();
  setAccess(token);

  return token;
}

function setAccess(token: Uint8Array<ArrayBuffer>) {
  const encoded = base64encode(token);
  localStorage.setItem(ACCESS_TOKEN, encoded);
}

async function trySigningToken(token: Uint8Array<ArrayBuffer>) {
  const encoded = localStorage.getItem(TOKEN_SIGNING_KEY);

  if (!encoded) return token;

  const exp = new ArrayBuffer(8);
  const buf = new DataView(exp);

  // todo: make the client exp settable in config
  buf.setBigUint64(
    0,
    BigInt(Math.floor(Date.now() / 1000) + DEFAULT_CLIENT_EXP_S),
    false,
  );

  const withExp = new Uint8Array([...token, ...new Uint8Array(exp)]);
  const decoded = base64decode(encoded);

  const signingKey = await crypto.subtle.importKey(
    "pkcs8",
    decoded,
    {
      name: "Ed25519",
    },
    false,
    ["sign"],
  );

  const signature = await crypto.subtle.sign("Ed25519", signingKey, withExp);
  return new Uint8Array([...withExp, ...new Uint8Array(signature)]);
}
