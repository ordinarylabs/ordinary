// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause
import * as utils from "../../v1/js/utils";
import { setRefreshToken, setTokenSigningKey } from "../../v1/js/auth";
const OIDC_PRIVATE_KEY = "ORDINARY_OIDC_PRIVATE_KEY";
const OIDC_SESSION_ID = "ORDINARY_OIDC_SESSION_ID";
const OIDC_VERIFYING_KEY = "ORDINARY_OIDC_VERIFYING_KEY";
const OIDC_SIGNING_KEY = "ORDINARY_OIDC_SIGNING_KEY";
const OIDC_EXTERNAL_REDIRECT = "ORDINARY_OIDC_EXTERNAL_REDIRECT";
function setOidcPrivateKey(privateKey) {
  localStorage.setItem(OIDC_PRIVATE_KEY, privateKey);
}
function getOidcPrivateKey() {
  return localStorage.getItem(OIDC_PRIVATE_KEY);
}
function setOidcSessionId(id) {
  localStorage.setItem(OIDC_SESSION_ID, id);
}
function getOidcSessionId() {
  return localStorage.getItem(OIDC_SESSION_ID);
}
function setOidcVerifyingKey(verifyingKey) {
  localStorage.setItem(OIDC_VERIFYING_KEY, verifyingKey);
}
function getOidcVerifyingKey() {
  return localStorage.getItem(OIDC_VERIFYING_KEY);
}
function setOidcSigningKey(signingKey) {
  localStorage.setItem(OIDC_SIGNING_KEY, signingKey);
}
function getOidcSigningKey() {
  return localStorage.getItem(OIDC_SIGNING_KEY);
}
export function setOidcExternalRedirect(redirect) {
  localStorage.setItem(OIDC_EXTERNAL_REDIRECT, redirect);
}
export function getOidcExternalRedirect() {
  return localStorage.getItem(OIDC_EXTERNAL_REDIRECT);
}
function clearAllOidcVars() {
  localStorage.removeItem(OIDC_EXTERNAL_REDIRECT);
  localStorage.removeItem(OIDC_SESSION_ID);
  localStorage.removeItem(OIDC_PRIVATE_KEY);
  localStorage.removeItem(OIDC_VERIFYING_KEY);
  localStorage.removeItem(OIDC_SIGNING_KEY);
}
export async function start(
  accounts_route,
  provider,
  publicKey = null,
  verifyingKey = null,
) {
  const isForExternal = publicKey && verifyingKey;
  let pubKey;
  if (isForExternal) {
    pubKey = publicKey;
    setOidcVerifyingKey(verifyingKey);
  } else {
    const dhKeypair = await crypto.subtle.generateKey(
      {
        name: "X25519",
      },
      true,
      ["deriveKey"],
    );
    const pubKeyBytes = new Uint8Array(
      await crypto.subtle.exportKey("raw", dhKeypair.publicKey),
    );
    const privKeyBytes = new Uint8Array(
      await crypto.subtle.exportKey("pkcs8", dhKeypair.privateKey),
    );
    pubKey = pubKeyBytes.toBase64({
      omitPadding: true,
      alphabet: "base64url",
    });
    const privKey = privKeyBytes.toBase64({
      omitPadding: true,
      alphabet: "base64url",
    });
    setOidcPrivateKey(privKey);
    const signingKeypair = await crypto.subtle.generateKey("Ed25519", true, [
      "sign",
      "verify",
    ]);
    const verifyingKeyBytes = new Uint8Array(
      await crypto.subtle.exportKey("raw", signingKeypair.publicKey),
    );
    const signingKeyBytes = new Uint8Array(
      await crypto.subtle.exportKey("pkcs8", signingKeypair.privateKey),
    );
    setOidcVerifyingKey(
      verifyingKeyBytes.toBase64({
        omitPadding: true,
        alphabet: "base64url",
      }),
    );
    setOidcSigningKey(
      signingKeyBytes.toBase64({
        omitPadding: true,
        alphabet: "base64url",
      }),
    );
  }
  const res = await fetch("/v1/accounts/oidc/start", {
    method: "POST",
    body: JSON.stringify({
      provider,
      public_key: pubKey,
    }),
    headers: await utils.getHeaders(accounts_route, false, { cookies: false }),
  });
  const { session_id, auth_url } = await res.json();
  setOidcSessionId(session_id);
  return auth_url;
}
export async function finish(
  accounts_route,
  code,
  state,
  decryptAndStore = true,
) {
  const res = await fetch("/v1/accounts/oidc/finish", {
    method: "POST",
    body: JSON.stringify({
      session_id: getOidcSessionId(),
      verifying_key: getOidcVerifyingKey(),
      state,
      code,
    }),
    headers: await utils.getHeaders(accounts_route, false, { cookies: false }),
  });
  const { account, public_key, token, iv } = await res.json();
  const publicKey = Uint8Array.fromBase64(public_key, {
    alphabet: "base64url",
  });
  const nonce = Uint8Array.fromBase64(iv, {
    alphabet: "base64url",
  });
  const encryptedToken = Uint8Array.fromBase64(token, {
    alphabet: "base64url",
  });
  if (decryptAndStore) {
    const ephemeralPubKey = await crypto.subtle.importKey(
      "raw",
      publicKey,
      {
        name: "X25519",
      },
      false,
      [],
    );
    const encodedPrivateKey = getOidcPrivateKey();
    if (!encodedPrivateKey) {
      throw new Error("private key not present");
    }
    const decodedPrivateKey = Uint8Array.fromBase64(encodedPrivateKey, {
      alphabet: "base64url",
    });
    const privateKey = await crypto.subtle.importKey(
      "pkcs8",
      decodedPrivateKey,
      {
        name: "X25519",
      },
      false,
      ["deriveKey"],
    );
    const sharedSecret = await crypto.subtle.deriveKey(
      {
        name: "X25519",
        public: ephemeralPubKey,
      },
      privateKey,
      {
        name: "AES-GCM",
        length: 256,
      },
      false,
      ["decrypt"],
    );
    const decrypted = await crypto.subtle.decrypt(
      { name: "AES-GCM", iv: nonce },
      sharedSecret,
      encryptedToken,
    );
    const refreshToken = new Uint8Array(decrypted);
    const encodedSigningKey = getOidcSigningKey();
    if (!encodedSigningKey) {
      throw new Error("signing key not present");
    }
    setTokenSigningKey(
      Uint8Array.fromBase64(encodedSigningKey, { alphabet: "base64url" }),
    );
    setRefreshToken(refreshToken);
    clearAllOidcVars();
  } else {
    clearAllOidcVars();
    return [account, publicKey, encryptedToken, nonce];
  }
}
