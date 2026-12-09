// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import { getSchema, getVersion } from "./core";
import { getFlags } from "./flags";
import { eventsFactory } from "../../../v1/js/events";

export const events = eventsFactory(async () => {
  const config = await getSchema();
  const version = config?.version ?? (await getVersion());
  const flags = (await getFlags()) ?? {};
  const { max_delay, min_delay, max_buffer, max_batch } =
    (await getSchema())?.logging?.client ?? {};

  return {
    client_log: false,
    version,
    beacon: "/.ordinary/v1/events",
    flags,
    max_delay,
    min_delay,
    max_buffer,
    max_batch,
  };
});

// allows app owner to check when/if requests are being loaded by a browser
export async function px() {
  await events.info("px", {
    ua: navigator.userAgent,
    ref: document.referrer ? document.referrer : null,
  });
}
