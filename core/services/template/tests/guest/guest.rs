// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

wit_bindgen::generate!({
    path: ["../bindgen", "../../src/ffi/v2", ".",],
    world: "ordinary:guest/guest",
    generate_all,
    additional_derives: [serde::Serialize]
});

use crate::exports::ordinary::template::run::Guest;
use crate::ordinary::bindgen::input;

struct TemplateComponent;

impl Guest for TemplateComponent {
    fn run(input: Vec<u8>) -> Result<Vec<u8>, String> {
        let input = input::get(&input)?;

        serde_json::to_vec(&input).map_err(|e| e.to_string())
        // Ok(input)
    }
}

export!(TemplateComponent);
