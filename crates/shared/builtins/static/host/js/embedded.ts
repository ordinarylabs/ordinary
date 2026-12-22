// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import type { Action, Level } from "../../v1/js/events";

const PARENT_ORIGIN = "{{ parent_origin }}";

let token: string | null = null;

window.addEventListener("message", (evt) => {
  if (evt.origin !== PARENT_ORIGIN) return;

  const kind = evt.data.kind;

  switch (kind) {
    case "client": {
      // handled elsewhere
      break;
    }
    default: {
      events.warn("unknown message kind", { kind });
      break;
    }
  }
});

export class Client {
  #call(
    method: "GET" | "QUERY" | "POST" | "PUT" | "DELETE" | "PATCH",
    path: string,
    body?: Uint8Array,
  ): Promise<{
    body: Uint8Array;
    status: number;
    headers: Headers;
  }> {
    const id = crypto.randomUUID();

    return new Promise((resolve, reject) => {
      let timeout: number | null = null;

      function listener(
        evt: MessageEvent<{
          kind: string;
          id: string;
          body: Uint8Array;
          status: number;
          headers: string; // JSON string
        }>,
      ) {
        if (
          evt.origin !== PARENT_ORIGIN ||
          evt.data.kind !== "client" ||
          evt.data.id !== id
        )
          return;

        resolve({
          body: evt.data.body,
          status: evt.data.status,
          headers: new Headers(JSON.parse(evt.data.headers)),
        });

        if (timeout) clearTimeout(timeout);
        window.removeEventListener("message", listener);
      }

      timeout = setTimeout(() => {
        window.removeEventListener("message", listener);
        reject("timeout");
      }, 5000);

      window.addEventListener("message", listener);

      window.top?.postMessage(
        {
          token,
          id,
          kind: "client",
          method,
          path,
          body,
        },
        PARENT_ORIGIN,
      );
    });
  }

  get(path: string) {
    return this.#call("GET", path);
  }

  query(path: string, body?: Uint8Array) {
    return this.#call("QUERY", path, body);
  }

  post(path: string, body?: Uint8Array) {
    return this.#call("POST", path, body);
  }

  put(path: string, body?: Uint8Array) {
    return this.#call("PUT", path, body);
  }

  patch(path: string, body?: Uint8Array) {
    return this.#call("PATCH", path, body);
  }

  delete(path: string) {
    return this.#call("DELETE", path);
  }
}

function event(lvl: Level, msg: string, fields?: Record<string, unknown>) {
  window.top?.postMessage(
    {
      token,
      kind: "event",
      lvl,
      msg,
      fields,
    },
    PARENT_ORIGIN,
  );
}

export const events: Record<
  Action,
  (msg: string, fields?: Record<string, unknown>) => void
> = {
  trace: (msg, fields) => {
    event("TRACE", msg, fields);
  },
  debug: (msg, fields) => {
    event("DEBUG", msg, fields);
  },
  info: (msg, fields) => {
    event("INFO", msg, fields);
  },
  warn: (msg, fields) => {
    event("WARN", msg, fields);
  },
  error: (msg, fields) => {
    event("ERROR", msg, fields);
  },
};

document.addEventListener("DOMContentLoaded", () => {
  token = document.getElementById("embedded-token")?.dataset?.token ?? null;
  window.top?.postMessage({ kind: "init", token }, PARENT_ORIGIN);
});
