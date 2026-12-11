// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import * as wasm from "../../v1/js/auth/wasm";
import * as shared from "../../v1/js/auth";
import * as utils from "../../v1/js/utils";
import * as oidc from "./oidc";
import { wrappedFetch } from "../../v1/js/utils";

const BASE_ACCOUNTS_ROUTE = "/v1/accounts";

async function register(
  account: string,
  password: string,
  domain: string,
  invite_token: string,
) {
  return wasm.register(
    account,
    password,
    domain,
    true,
    "Sha256",
    BASE_ACCOUNTS_ROUTE,
    "/client.wasm",
    invite_token,
  );
}

async function login(
  account: string,
  password: string,
  mfa_code: string,
  domain: string,
  verifying_key: Uint8Array<ArrayBuffer> | null = null,
) {
  return wasm.login(
    account,
    password,
    mfa_code,
    domain,
    "Sha256",
    BASE_ACCOUNTS_ROUTE,
    "/client.wasm",
    verifying_key,
  );
}

async function getAccess() {
  return await shared.getAccess(BASE_ACCOUNTS_ROUTE, true, true);
}

async function getHeaders(params?: { authorization: boolean }) {
  return await utils.getHeaders(BASE_ACCOUNTS_ROUTE, true, params);
}

async function extract_account_name_from_access_token(
  access_token: Uint8Array<ArrayBuffer>,
) {
  return await wasm.extract_account_name_from_access_token(
    "/client.wasm",
    access_token,
  );
}

async function extract_app_domain_from_host_access_token(
  access_token: Uint8Array<ArrayBuffer>,
) {
  return await wasm.extract_app_domain_from_host_access_token(
    "/client.wasm",
    access_token,
  );
}

async function redirectOut(
  redirectToSafe: () => void,
  refreshToken: Uint8Array<ArrayBuffer>,
  pubKeyBytes: Uint8Array<ArrayBuffer>,
  redirect: string,
  account: string,
  nonce: Uint8Array<ArrayBuffer> | null = null,
) {
  const body = new URLSearchParams();

  if (!nonce) {
    const pubKey = await crypto.subtle.importKey(
      "raw",
      pubKeyBytes,
      {
        name: "X25519",
      },
      false,
      [],
    );

    const browserKeypair = await crypto.subtle.generateKey(
      {
        name: "X25519",
      },
      true,
      ["deriveKey"],
    );

    const browserPubKeyBytes = new Uint8Array(
      await crypto.subtle.exportKey("raw", browserKeypair.publicKey),
    );

    const sharedSecret = await crypto.subtle.deriveKey(
      {
        name: "X25519",
        public: pubKey,
      },
      browserKeypair.privateKey,
      {
        name: "AES-GCM",
        length: 256,
      },
      false,
      ["encrypt"],
    );

    const iv = window.crypto.getRandomValues(new Uint8Array(12));

    const encryptedToken = new Uint8Array(
      await crypto.subtle.encrypt(
        { name: "AES-GCM", iv },
        sharedSecret,
        refreshToken,
      ),
    );

    const encodedPubKey = browserPubKeyBytes.toBase64({
      omitPadding: true,
      alphabet: "base64url",
    });

    const encodedIv = iv.toBase64({
      omitPadding: true,
      alphabet: "base64url",
    });

    const encodedToken = encryptedToken.toBase64({
      omitPadding: true,
      alphabet: "base64url",
    });

    body.append("public", encodedPubKey);
    body.append("iv", encodedIv);
    body.append("token", encodedToken);
    body.append("account", account);
  } else {
    const encodedPubKey = pubKeyBytes.toBase64({
      omitPadding: true,
      alphabet: "base64url",
    });

    const encodedIv = nonce.toBase64({
      omitPadding: true,
      alphabet: "base64url",
    });

    const encodedToken = refreshToken.toBase64({
      omitPadding: true,
      alphabet: "base64url",
    });

    body.append("public", encodedPubKey);
    body.append("iv", encodedIv);
    body.append("token", encodedToken);
    body.append("account", account);
  }

  try {
    await wrappedFetch(redirect, {
      method: "POST",
      body,
    });

    alert(`refresh token sent to external client!`);
    redirectToSafe();
  } catch (err) {
    alert(`failed to send refresh token to external client.\nERROR: ${err}`);
    redirectToSafe();
  }
}

export const auth = {
  login,
  register,
  logout: () => shared.logout(BASE_ACCOUNTS_ROUTE, true, true),
  getAccess,
  getHeaders,
  extract_account_name_from_access_token,
  extract_app_domain_from_host_access_token,
  oidcStart: (
    account: string,
    provider: string,
    publicKey: string | null = null,
    verifyingKey: string | null = null,
  ) =>
    oidc.start(BASE_ACCOUNTS_ROUTE, account, provider, publicKey, verifyingKey),
  oidcFinish: (code: string, state: string, decryptAndStore = true) =>
    oidc.finish(BASE_ACCOUNTS_ROUTE, code, state, decryptAndStore),
  setOidcInviteToken: oidc.setOidcInviteToken,
  setOidcExternalRedirect: oidc.setOidcExternalRedirect,
  getOidcExternalRedirect: oidc.getOidcExternalRedirect,
  redirectOut,
};
