// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import * as utils from "../../v1/js/utils";
import { setRefreshToken, setTokenSigningKey } from "../../v1/js/auth";
import { wrappedFetch } from "../../v1/js/utils";

const OIDC_ACCOUNT = "ORDINARY_OIDC_ACCOUNT";
const OIDC_PRIVATE_KEY = "ORDINARY_OIDC_PRIVATE_KEY";
const OIDC_SESSION_ID = "ORDINARY_OIDC_SESSION_ID";
const OIDC_VERIFYING_KEY = "ORDINARY_OIDC_VERIFYING_KEY";
const OIDC_SIGNING_KEY = "ORDINARY_OIDC_SIGNING_KEY";
const OIDC_INVITE_TOKEN = "ORDINARY_OIDC_INVITE_TOKEN";
const OIDC_EXTERNAL_REDIRECT = "ORDINARY_OIDC_EXTERNAL_REDIRECT";

function setOidcAccount(account: string) {
  localStorage.setItem(OIDC_ACCOUNT, account);
}

function getOidcAccount() {
  return localStorage.getItem(OIDC_ACCOUNT);
}

function setOidcPrivateKey(privateKey: string) {
  localStorage.setItem(OIDC_PRIVATE_KEY, privateKey);
}

function getOidcPrivateKey() {
  return localStorage.getItem(OIDC_PRIVATE_KEY);
}

function setOidcSessionId(id: string) {
  localStorage.setItem(OIDC_SESSION_ID, id);
}

function getOidcSessionId() {
  return localStorage.getItem(OIDC_SESSION_ID);
}

function setOidcVerifyingKey(verifyingKey: string) {
  localStorage.setItem(OIDC_VERIFYING_KEY, verifyingKey);
}

function getOidcVerifyingKey() {
  return localStorage.getItem(OIDC_VERIFYING_KEY);
}

function setOidcSigningKey(signingKey: string) {
  localStorage.setItem(OIDC_SIGNING_KEY, signingKey);
}

function getOidcSigningKey() {
  return localStorage.getItem(OIDC_SIGNING_KEY);
}

export function setOidcInviteToken(inviteToken: string) {
  localStorage.setItem(OIDC_INVITE_TOKEN, inviteToken);
}

function getOidcInviteToken() {
  return localStorage.getItem(OIDC_INVITE_TOKEN);
}

export function setOidcExternalRedirect(redirect: string) {
  localStorage.setItem(OIDC_EXTERNAL_REDIRECT, redirect);
}

export function getOidcExternalRedirect() {
  return localStorage.getItem(OIDC_EXTERNAL_REDIRECT);
}

function clearAllOidcVars() {
  localStorage.removeItem(OIDC_ACCOUNT);
  localStorage.removeItem(OIDC_EXTERNAL_REDIRECT);
  localStorage.removeItem(OIDC_SESSION_ID);
  localStorage.removeItem(OIDC_PRIVATE_KEY);
  localStorage.removeItem(OIDC_VERIFYING_KEY);
  localStorage.removeItem(OIDC_SIGNING_KEY);
  localStorage.removeItem(OIDC_INVITE_TOKEN);
}

export async function start(
  accounts_route: string,
  account: string,
  provider: string,
  publicKey: string | null = null,
  verifyingKey: string | null = null,
) {
  setOidcAccount(account);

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

  const res = await wrappedFetch(`${accounts_route}/oidc/start`, {
    method: "POST",
    body: JSON.stringify({
      provider,
      public_key: pubKey,
    }),
    headers: {
      "content-type": "application/json",
      ...(await utils.getHeaders(accounts_route, false, { cookies: false })),
    },
  });

  const { session_id, auth_url } = await res.json();

  setOidcSessionId(session_id);

  return auth_url;
}

export async function finish(
  accounts_route: string,
  code: string,
  state: string,
  decryptAndStore = true,
) {
  const account = getOidcAccount();
  const inviteToken = getOidcInviteToken();

  const res = await wrappedFetch(`${accounts_route}/oidc/finish`, {
    method: "POST",
    body: JSON.stringify({
      session_id: getOidcSessionId(),
      verifying_key: getOidcVerifyingKey(),
      state,
      code,
      account,
    }),
    headers: {
      "content-type": "application/json",
      ...(await utils.getHeaders(accounts_route, false, { cookies: false })),
      ...(inviteToken ? { authorization: `Bearer ${inviteToken}` } : {}),
    },
  });

  const { public_key, token, iv } = await res.json();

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
