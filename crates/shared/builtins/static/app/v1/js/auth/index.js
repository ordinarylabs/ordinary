// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

import { login as login_js, register as register_js } from "./js";
import { login as login_wasm, register as register_wasm } from "./wasm";

const js = { register: register_js, login: login_js };
const wasm = { register: register_wasm, login: login_wasm };

export const auth = { js, wasm };
