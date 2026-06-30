// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

wit_bindgen::generate!({
    path: "../../src/ffi/v2",
    world: "template"
});

struct TemplateComponent;

impl Guest for TemplateComponent {
    fn run(input: Vec<u8>) -> Result<Vec<u8>, String> {
        Ok(input)
    }
}

export!(TemplateComponent);
