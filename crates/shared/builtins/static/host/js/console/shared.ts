// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

// @ts-expect-error external import
import { auth } from "/auth.js";
// @ts-expect-error external import
import { px } from "/events.js";

const APP_DOMAIN = "ORDINARY_APP_DOMAIN";

let app_domain = localStorage.getItem(APP_DOMAIN);

export async function getAppDomain() {
  if (app_domain) return app_domain;

  const access_token = await auth.getAccess();

  app_domain = (await auth.extract_app_domain_from_host_access_token(
    access_token,
  )) as string;
  localStorage.setItem(APP_DOMAIN, app_domain);

  return app_domain;
}

interface FunctionConfig {
  name: string;
}

// todo: evaluate json-schema-to-typescript
interface AppConfig {
  functions?: FunctionConfig[];
  http?: unknown;
}

let app_config: AppConfig | null = null;

export async function getAppConfig() {
  if (app_config) return app_config;

  const res = await fetch(`/v1/app/config?domain=${await getAppDomain()}`, {
    headers: await auth.getHeaders({ authorization: true }),
    cache: "default",
  });

  app_config = (await res.json()) as AppConfig;
  return app_config;
}

export function setTitle(title: string) {
  const titleEl = document.getElementById("title");

  if (!titleEl) return;
  titleEl.textContent = title;
}

export { auth, px };
