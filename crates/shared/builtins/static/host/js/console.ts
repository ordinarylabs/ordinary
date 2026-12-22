// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import * as assets from "./console/assets";
import * as configuration from "./console/configuration";
import * as extensions from "./console/extensions";
import * as functions from "./console/functions";
import * as http from "./console/http";

import { setTitle, px } from "./console/shared";

async function init() {
  px();

  const REFRESH_TOKEN = "ORDINARY_REFRESH_TOKEN";
  const loggedIn = localStorage.getItem(REFRESH_TOKEN) !== null;

  if (!loggedIn) {
    window.location = (window.location.protocol +
      "//" +
      window.location.host +
      "/login") as string & Location;
  }

  window.addEventListener("popstate", async () => {
    await navForPathname();
  });

  await navForPathname();

  await assets.init();
  await configuration.init();
  await extensions.init();
  await functions.init();
  await http.init();
}

async function navForPathname() {
  switch (window.location.pathname) {
    case assets.ASSETS_METADATA_PATHNAME: {
      await assets.navToAssetsMetadata(true);
      break;
    }
    case configuration.CONFIGURATION_PATHNAME: {
      await configuration.navToConfiguration(true);
      break;
    }
    case http.HTTP_PATHNAME: {
      await http.navToHttp(true);
      break;
    }
    default: {
      if (
        window.location.pathname.startsWith(extensions.EXTENSION_BASE_PATHNAME)
      ) {
        const name = window.location.pathname.split("/").at(-1);

        if (name) {
          await extensions.navToExtension(name, true);
          break;
        }
      } else if (
        window.location.pathname.startsWith(functions.FUNCTION_BASE_PATHNAME)
      ) {
        const name = window.location.pathname.split("/").at(-1);

        if (name) {
          await functions.navToFunction(name, true);
          break;
        }
      }

      history.replaceState({ title: "console" }, "", "/console");

      setTitle("console");

      const contentEl = document.getElementById("content");
      if (contentEl) {
        contentEl.textContent = "";
      }

      break;
    }
  }
}

document.addEventListener("DOMContentLoaded", init);
