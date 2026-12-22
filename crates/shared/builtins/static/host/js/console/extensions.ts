// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import { getAppDomain, setTitle, auth } from "./shared";

const EMBEDDED_TOKEN_KEY = "ORDINARY_EMBEDDED_TOKEN_KEY";
export const EXTENSION_BASE_PATHNAME = "/console/extensions/";

export async function init() {
  const extRes = await fetch("/v1/extensions");
  const extJson = await extRes.json();

  const extList = document.getElementById("extensions-list");

  if (extList && Array.isArray(extJson)) {
    for (let i = 0; i < extJson.length; i += 1) {
      const ext = extJson[i];
      const name = ext.name;

      const extLi = document.createElement("li");
      const extButton = document.createElement("button");

      extButton.classList += "unstyled";
      extButton.textContent = name;

      extButton.addEventListener("click", async () => {
        await navToExtension(name);
      });

      extLi.appendChild(extButton);
      extList.appendChild(extLi);
    }
  }
}

export async function navToExtension(name: string, replaceState?: boolean) {
  setTitle(`extensions > ${name}`);

  const details = document.getElementById(
    "extensions-details",
  ) as HTMLDetailsElement | null;

  if (details) {
    details.open = true;
  }

  if (replaceState) {
    history.replaceState({}, "");
  } else {
    history.pushState({}, "", `${EXTENSION_BASE_PATHNAME}${name}`);
  }

  const iframeEl = document.createElement("iframe");
  iframeEl.sandbox = "allow-scripts";

  const appDomain = await getAppDomain();

  const res = await fetch(`/x/${name}/?domain=${appDomain}`, {
    headers: await auth.getHeaders({ authorization: true }),
  });

  const token = await getEmbeddedToken(appDomain, name);

  iframeEl.srcdoc = (await res.text()).replace(
    "<body>",
    `<body><span id="embedded-token" data-token="${token}"></span>`,
  );

  const contentEl = document.getElementById("content");
  if (contentEl) {
    contentEl.replaceChildren(iframeEl);
  }
}

async function getEmbeddedToken(app: string, ext: string) {
  let tokenKey = localStorage.getItem(EMBEDDED_TOKEN_KEY);

  if (!tokenKey) {
    const arr = new Uint8Array(32);
    crypto.getRandomValues(arr);

    tokenKey = arr.toBase64({
      omitPadding: true,
      alphabet: "base64url",
    });

    localStorage.setItem(EMBEDDED_TOKEN_KEY, tokenKey);
  }

  const enc = new TextEncoder();
  const claims = enc.encode(
    JSON.stringify({ id: crypto.randomUUID(), app, ext }),
  );

  const keyed = new Uint8Array([
    ...Uint8Array.fromBase64(tokenKey, {
      alphabet: "base64url",
    }),
    ...claims,
  ]);

  const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", keyed));

  const encodedClaims = claims.toBase64({
    omitPadding: true,
    alphabet: "base64url",
  });
  const encodedHash = hash.toBase64({
    omitPadding: true,
    alphabet: "base64url",
  });

  return `${encodedClaims}.${encodedHash}`;
}
