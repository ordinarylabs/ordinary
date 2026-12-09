// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import { eventsFactory } from "../../v1/js/events";

export const events = eventsFactory(async () => ({
  client_log: true,
  version: "{{ version }}",
  beacon: "/v1/events",
}));

export async function px() {
  await events.info("px", {
    ua: navigator.userAgent,
    ref: document.referrer ? document.referrer : null,
  });
}
