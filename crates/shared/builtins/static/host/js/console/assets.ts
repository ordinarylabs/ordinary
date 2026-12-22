// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import { getAppDomain, setTitle, auth } from "./shared";
export const ASSETS_METADATA_PATHNAME = "/console/assets/metadata";

export async function init() {
  const assetsMetaBtn = document.getElementById("assets-metadata");
  if (!assetsMetaBtn) return;

  assetsMetaBtn.addEventListener("click", async () => {
    await navToAssetsMetadata();
  });
}

export async function navToAssetsMetadata(replaceState?: boolean) {
  setTitle("assets > metadata");

  const details = document.getElementById(
    "assets-details",
  ) as HTMLDetailsElement | null;

  if (details) {
    details.open = true;
  }

  if (replaceState) {
    history.replaceState({}, "");
  } else {
    history.pushState({}, "", ASSETS_METADATA_PATHNAME);
  }

  const res = await fetch(
    `/v1/app/assets/metadata?domain=${await getAppDomain()}`,
    {
      headers: await auth.getHeaders({ authorization: true }),
    },
  );

  const metadata = await res.json();

  const configEl = document.createElement("pre");
  configEl.textContent = JSON.stringify(metadata, null, 2);

  const contentEl = document.getElementById("content");
  if (contentEl) {
    contentEl.replaceChildren(configEl);
  }
}
