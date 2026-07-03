// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

wit_bindgen::generate!({
    path: "../bindgen.wit",
    world: "bindgen"
});

use crate::exports::ordinary::bindgen::input::{Content, Fields, First, Globals, Guest, Input};

struct BindgenComponent;

impl Guest for BindgenComponent {
    fn get(input: Vec<u8>) -> Result<Input, String> {
        flexbuffer_vector_to_input(&input).map_err(|e| e.to_string())
    }
}

export!(BindgenComponent);

#[inline]
fn flexbuffer_vector_to_input(buffer: &[u8]) -> Result<Input, Box<dyn std::error::Error>> {
    let root = flexbuffers::Reader::get_root(buffer)?;
    let root_vec = root.as_vector();

    let globals_vec = flexbuffers::Reader::get_root(root_vec.idx(4).as_blob().0)?.as_vector();
    let fields_vec = flexbuffers::Reader::get_root(root_vec.idx(5).as_blob().0)?.as_vector();

    let content_vec = flexbuffers::Reader::get_root(root_vec.idx(6).as_blob().0)?.as_vector();
    let all_content_vec = content_vec.idx(0).as_vector();

    Ok(Input {
        domain: root_vec.idx(0).as_str().into(),
        version: root_vec.idx(1).as_str().into(),
        canonical: root_vec.idx(2).as_str().into(),
        globals: Globals {
            test_global: globals_vec.idx(0).as_str().into(),
        },
        fields: Fields {
            test_template_field: fields_vec.idx(0).as_str().into(),
        },
        host: root_vec.idx(3).as_str().into(),
        content: Content {
            all_content: all_content_vec
                .iter()
                .map(|n| {
                    let n_vec = n.as_vector();
                    First {
                        field_one: n_vec.idx(0).as_str().into(),
                    }
                })
                .collect::<Vec<_>>(),
        },
    })
}
