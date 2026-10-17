// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause
import * as shared from "../../v1/js/auth/wasm";
import * as oidc from "./oidc";
const BASE_ACCOUNTS_ROUTE = "/v1/accounts";
async function register(account, password, domain, invite_token) {
  return shared.register(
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
  account,
  password,
  mfa_code,
  domain,
  verifying_key = null,
) {
  return shared.login(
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
async function redirectOut(
  redirectToSafe,
  refreshToken,
  pubKeyBytes,
  redirect,
  account,
  nonce = null,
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
    await fetch(redirect, {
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
  oidcStart: (provider, publicKey = null, verifyingKey = null) =>
    oidc.start(BASE_ACCOUNTS_ROUTE, provider, publicKey, verifyingKey),
  oidcFinish: (code, state, decryptAndStore = true) =>
    oidc.finish(BASE_ACCOUNTS_ROUTE, code, state, decryptAndStore),
  setOidcExternalRedirect: oidc.setOidcExternalRedirect,
  getOidcExternalRedirect: oidc.getOidcExternalRedirect,
  redirectOut,
};
