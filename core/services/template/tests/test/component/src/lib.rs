// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

wit_bindgen::generate!({
    path: ["../.ordinary/test/bindgen.wit", "../.ordinary/test/host.wit", "guest.wit"],
    world: "ordinary:guest/guest",
    generate_all,
    additional_derives: [serde::Serialize]
});

use crate::exports::ordinary::host::run::Guest;
use crate::ordinary::bindgen::input::{OInput, get};
use crate::ordinary::host::events::event;
use crate::ordinary::host::events::{Level, Span};
use askama::Template;

#[derive(askama::Template)]
#[template(path = "template.html")]
struct OrdinaryTemplate {
    template: OInput,
}

struct Component;

impl Guest for Component {
    fn run(input: Vec<u8>) -> Result<Vec<u8>, String> {
        event(
            Level::Info,
            "standalone_event",
            &[("a_field".into(), "hello world".into())],
        );

        Span::new(Level::Info, "my_span", true, &[]).event(
            Level::Info,
            "started",
            &[("my_field".into(), "\"10\"".into())],
        );

        let input = get(&input)?;

        let mut rendered = Vec::new();

        OrdinaryTemplate { template: input }
            .write_into(&mut rendered)
            .map_err(|err| err.to_string())?;

        Ok(rendered)
    }
}

export!(Component);
