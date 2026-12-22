// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import { getAppConfig, setTitle } from "./shared";

export const FUNCTION_BASE_PATHNAME = "/console/functions/";

export async function init() {
  const config = await getAppConfig();
  const functionsList = document.getElementById("functions-list");

  if (functionsList && config.functions) {
    for (let i = 0; i < config.functions.length; i += 1) {
      const fn = config.functions[i];
      const name = fn.name;

      const functionLi = document.createElement("li");
      const functionBtn = document.createElement("button");

      functionBtn.classList += "unstyled";
      functionBtn.textContent = name;

      functionBtn.addEventListener("click", async () => {
        await navToFunction(name);
      });

      functionLi.appendChild(functionBtn);
      functionsList.appendChild(functionLi);
    }
  }
}

export async function navToFunction(name: string, replaceState?: boolean) {
  setTitle(`functions > ${name}`);

  const details = document.getElementById(
    "functions-details",
  ) as HTMLDetailsElement | null;

  if (details) {
    details.open = true;
  }

  if (replaceState) {
    history.replaceState({}, "");
  } else {
    history.pushState({}, "", `${FUNCTION_BASE_PATHNAME}${name}`);
  }

  const config = await getAppConfig();

  const fn = config.functions?.find((fn) => {
    return fn.name === name;
  });

  if (!fn) return;

  const configEl = document.createElement("pre");
  configEl.textContent = JSON.stringify(fn, null, 2);

  const contentEl = document.getElementById("content");
  if (contentEl) {
    contentEl.replaceChildren(configEl);
  }
}
