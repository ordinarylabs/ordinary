// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import { getAppConfig, setTitle } from "./shared";

export const HTTP_PATHNAME = "/console/http";

export async function init() {
  const httpConfigBtn = document.getElementById("http-configuration");
  if (!httpConfigBtn) return;

  httpConfigBtn.addEventListener("click", async () => {
    await navToHttp();
  });
}

export async function navToHttp(replaceState?: boolean) {
  setTitle("HTTP");

  if (replaceState) {
    history.replaceState({}, "");
  } else {
    history.pushState({}, "", HTTP_PATHNAME);
  }

  const config = (await getAppConfig()).http ?? {};

  const configEl = document.createElement("pre");
  configEl.textContent = JSON.stringify(config, null, 2);

  const contentEl = document.getElementById("content");
  if (contentEl) {
    contentEl.replaceChildren(configEl);
  }
}
