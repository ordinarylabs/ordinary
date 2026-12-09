// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

const REFRESH_TOKEN = "ORDINARY_REFRESH_TOKEN";

async function init() {
  const registerLoginNav = document.getElementById("register-login");
  const accountNav = document.getElementById("account");

  const loggedIn = localStorage.getItem(REFRESH_TOKEN) !== null;

  if (loggedIn && registerLoginNav && accountNav) {
    registerLoginNav.classList.add("hidden");
    accountNav.classList.remove("hidden");
  }
}

window.addEventListener("DOMContentLoaded", init);
