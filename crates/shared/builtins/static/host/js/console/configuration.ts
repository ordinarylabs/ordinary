// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import { getAppConfig, setTitle } from "./shared";

export const CONFIGURATION_PATHNAME = "/console/configuration";

export async function init() {
  const appConfigBtn = document.getElementById("app-configuration");
  if (!appConfigBtn) return;

  appConfigBtn.addEventListener("click", async () => {
    await navToConfiguration();
  });
}

export async function navToConfiguration(replaceState?: boolean) {
  setTitle("configuration");

  if (replaceState) {
    history.replaceState({}, "");
  } else {
    history.pushState({}, "", CONFIGURATION_PATHNAME);
  }

  const configEl = document.createElement("pre");
  configEl.textContent = JSON.stringify(await getAppConfig(), null, 2);

  const contentEl = document.getElementById("content");
  if (contentEl) {
    contentEl.replaceChildren(configEl);
  }
}
