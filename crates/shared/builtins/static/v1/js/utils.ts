// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import __wbg_init from "../wasm/client";
import { getAccess } from "./auth";

export async function wrappedFetch(...args: Parameters<typeof fetch>) {
  const res = await fetch(...args);

  const rid = res.headers.get("x-request-id");
  const server = res.headers.get("server");

  const status = res.status;

  if (status >= 400) {
    const msg = await res.text();
    const text = `${rid} - ${server} | [${status}]: ${msg}`;

    if (status >= 500) {
      // todo: use ordinary events
      console.error(text);
    } else {
      console.warn(text);
    }

    const errBox = document.createElement("aside");
    errBox.textContent = text;
    errBox.className = "error-box";

    const body = document.getElementsByTagName("body").item(0);
    body?.appendChild(errBox);

    setTimeout(() => {
      body?.removeChild(errBox);
    }, 5000);

    throw new Error(text);
  }

  return res;
}

export async function cachedGet(
  moduleOrPath: string | Request | URL,
  force?: boolean,
) {
  return await wrappedFetch(moduleOrPath, {
    headers: {
      ...((await getHeaders("", false)) ?? {}),
    },
    cache: force ? "reload" : "default",
  });
}

let wasmInitialized = false;

export async function wasmInit(path: string) {
  if (!wasmInitialized) {
    const cachedWasm = cachedGet(path);
    await __wbg_init(cachedWasm);

    wasmInitialized = true;
  }
}

export function base64encode(value: Uint8Array<ArrayBuffer>) {
  return value.toBase64({
    omitPadding: true,
    alphabet: "base64url",
  });
}

export function base64decode(value: string) {
  return Uint8Array.fromBase64(value, {
    alphabet: "base64url",
  });
}

export async function compress(
  value: string | Uint8Array<ArrayBuffer>,
  mime: string,
) {
  const blob = new Blob([value], { type: mime });

  const deflate = await new Response(
    blob.stream().pipeThrough(new CompressionStream("deflate")),
  ).bytes();

  return ["deflate", deflate] as const;
}

export async function tryCompress(value: string, mime: string, force: boolean) {
  const [compression, compressed] = await compress(value, mime);
  const useCompressed = compressed.length < value.length || force;

  return {
    body: useCompressed ? compressed : value,
    headers: {
      "content-type": mime,
      ...(useCompressed ? { "content-encoding": compression } : {}),
    },
  };
}

const CORRELATION = "ORDINARY_CORRELATION_ID";
let correlationId: string;

export function getCorrelationId() {
  if (correlationId) return correlationId;

  correlationId = sessionStorage.getItem(CORRELATION) ?? "";

  if (correlationId) {
    return correlationId;
  }

  correlationId = crypto.randomUUID();
  sessionStorage.setItem(CORRELATION, correlationId);

  return correlationId;
}

export async function getHeaders(
  baseRoute: string,
  cookies_enabled: boolean,
  params?: {
    cookies?: boolean;
    requestId?: boolean;
    correlationId?: boolean;
    authorization?: boolean;
  },
) {
  const {
    cookies = true,
    requestId = true,
    correlationId = true,
    authorization = false,
  } = params ?? {};

  const token = authorization
    ? await getAccess(baseRoute, cookies, cookies_enabled)
    : new Uint8Array([]);

  return {
    ...(requestId ? { "x-request-id": crypto.randomUUID() } : {}),
    ...(correlationId ? { "x-correlation-id": getCorrelationId() } : {}),
    ...(authorization
      ? { authorization: `Bearer ${base64encode(token)}` }
      : {}),
  };
}
