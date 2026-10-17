// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause
import { cachedGet, getHeaders } from "../../../v1/js/utils";
export const BASE_ACCOUNTS_ROUTE = "/.ordinary/v1/accounts";
let version;
export async function getVersion() {
  if (version) return version;
  try {
    const res = await fetch("/.ordinary/version", {
      headers: await getHeaders(BASE_ACCOUNTS_ROUTE, false),
    });
    version = await res.text();
    return version;
  } catch (err) {
    console.error(err);
    return "0.0.0";
  }
}
const SCHEMA_PATH = "/.ordinary/schema";
let config;
export async function getSchema() {
  if (config) return config;
  const DEFAULT_CONFIG = {
    version: await getVersion(),
    flags: [],
    auth: {
      cookies_enabled: false,
    },
  };
  try {
    const res = await cachedGet(SCHEMA_PATH);
    const json = await res.json();
    config = { ...DEFAULT_CONFIG, ...json };
    if (config.version !== DEFAULT_CONFIG.version) {
      const res = await cachedGet(SCHEMA_PATH, true);
      const json = await res.json();
      config = { ...DEFAULT_CONFIG, ...json };
    }
  } catch (err) {
    console.error(err);
    config = DEFAULT_CONFIG;
  }
  return config;
}
