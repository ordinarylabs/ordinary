// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

// @ts-expect-error external import
import { events } from "/events.js";

// @ts-expect-error external import
import { auth } from "/auth.js";

const EMBEDDED_TOKEN_KEY = "ORDINARY_EMBEDDED_TOKEN_KEY";

window.addEventListener("message", async (evt) => {
  if (evt.origin !== "null") return;

  const tokenKey = localStorage.getItem(EMBEDDED_TOKEN_KEY);
  if (!tokenKey) {
    await events.error("no stored token key");
    return;
  }

  const [claims, hash] = evt.data.token.split(".");

  const decodedClaims = Uint8Array.fromBase64(claims, {
    alphabet: "base64url",
  });

  const keyed = new Uint8Array([
    ...Uint8Array.fromBase64(tokenKey, {
      alphabet: "base64url",
    }),
    ...decodedClaims,
  ]);

  const check = new Uint8Array(await crypto.subtle.digest("SHA-256", keyed));

  const decodedHash = Uint8Array.fromBase64(hash, {
    alphabet: "base64url",
  });

  const checkIsFailed =
    check.length !== decodedHash.length ||
    !check.every((val, i) => val === decodedHash[i]);

  if (checkIsFailed) {
    await events.warn("invalid embedded token");
    return;
  }

  const dec = new TextDecoder();

  const json = dec.decode(decodedClaims);

  const { id, app, ext } = JSON.parse(json);

  const kind = evt.data.kind;

  switch (kind) {
    case "init": {
      await events.info("px", {
        ua: navigator.userAgent,
        ref: document.referrer ? document.referrer : null,
        app,
        ext,
      });

      break;
    }
    case "client": {
      const id = evt.data.id;
      const method = evt.data.method;
      const path = `/x/${ext}${evt.data.path}?domain=${app}`;
      const body = evt.data.body;

      if (
        !["GET", "QUERY", "POST", "PUT", "DELETE", "PATCH"].includes(method)
      ) {
        await events.warn("unknown client method", { method });
        return;
      }

      const res = await fetch(path, {
        method,
        headers: await auth.getHeaders({ authorization: true }),
        ...(body ? { body } : {}),
      });

      evt.source?.postMessage(
        {
          kind: "client",
          body: await res.bytes(),
          headers: JSON.stringify(headersToMap(res.headers)),
          status: res.status,
          id,
        },
        { targetOrigin: "*" }, // must be "*" because frame is loaded via srcdoc and origin is "null"
      );

      break;
    }
    case "event": {
      const msg = evt.data.msg;
      const fields = { ...(evt.data.fields ?? {}), eid: id, app, ext };

      const lvl = evt.data.lvl;

      switch (lvl) {
        case "TRACE": {
          await events.trace(msg, fields);
          break;
        }
        case "DEBUG": {
          await events.debug(msg, fields);
          break;
        }
        case "INFO": {
          await events.info(msg, fields);
          break;
        }
        case "WARN": {
          await events.warn(msg, fields);
          break;
        }
        case "ERROR": {
          await events.error(msg, fields);
          break;
        }
        default: {
          await events.warn("unknown event lvl", { lvl });
          break;
        }
      }
      break;
    }
    default: {
      await events.warn("unknown message kind", { kind });
      break;
    }
  }
});

function headersToMap(headers: Headers): Record<string, string> {
  const out: Record<string, string> = {};

  headers.entries().forEach(([key, val]) => {
    out[key] = val;
  });

  return out;
}
