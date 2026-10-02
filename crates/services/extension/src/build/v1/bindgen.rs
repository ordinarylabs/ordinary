// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use askama::Template;
use heck::{ToKebabCase, ToPascalCase, ToSnakeCase};
use ordinary_build_utils::r#gen::{
    field_to_wit_records, flexbuffer_builder, flexbuffer_to_nested_structs, flexbuffer_to_struct,
};
use ordinary_config::extension::ExtensionOperation;
use ordinary_config::{HostExtensionConfig, LanguageToolchain};
use ordinary_types::{Field, Kind};
use std::collections::BTreeMap;

pub const EXTENSION_WIT: &str = include_str!("../../runtime/v1/host.wit");
pub const GUEST_CARGO_TOML: &str = include_str!("templates/guest/Freight.toml");
pub const BRIDGE_CARGO_TOML: &str = include_str!("templates/bridge/Freight.toml");

#[derive(Template)]
#[template(path = "build.sh")]
struct BuildSh<'a> {
    name: &'a str,
    toolchain: LanguageToolchain,
}

#[derive(Template)]
#[template(path = "extension.wit")]
struct ExtensionWitTemplate {}

#[derive(Template)]
#[template(path = "guest.wit")]
struct GuestWitTemplate {
    ops: BTreeMap<String, ExtensionOperation>,
}

impl GuestWitTemplate {
    fn input_def(&self, op: &str) -> String {
        let mut out = String::new();
        let name = Self::input(op);

        if let Some(op) = self.ops.get(op) {
            let input_field = Field {
                name: name.clone(),
                kind: op.input.clone(),
                ..Default::default()
            };

            field_to_wit_records(&mut out, &input_field, Some(&name));
        }

        out
    }
    fn output_def(&self, op: &str) -> String {
        let mut out = String::new();
        let name = Self::output(op);

        if let Some(op) = self.ops.get(op) {
            let output_field = Field {
                name: name.clone(),
                kind: op.output.clone(),
                ..Default::default()
            };

            field_to_wit_records(&mut out, &output_field, Some(&name));
        }

        out
    }
    fn input(op: &str) -> String {
        let op_kebab = op.to_kebab_case();
        format!("{op_kebab}-input")
    }
    fn output(op: &str) -> String {
        let op_kebab = op.to_kebab_case();
        format!("{op_kebab}-output")
    }
}

#[derive(Template)]
#[template(path = "bridge.wit")]
struct BridgeWitTemplate {}

trait RsTemplate {
    fn input_field_structs(&self, input: &Kind) -> (String, Vec<String>) {
        flexbuffer_to_nested_structs(input)
    }

    fn input_struct(&self, input: &Kind) -> String {
        flexbuffer_to_struct(input.to_owned(), "", false)
    }

    fn output_flexbuffer_builder(&self, output: &Kind) -> String {
        flexbuffer_builder(output, &vec!["output".into()])
    }

    fn input(op: &str) -> String {
        let op_pascal = op.to_pascal_case();
        format!("{op_pascal}Input")
    }
}

fn def_name(kind: &Kind, fallback: &str) -> String {
    if let Kind::Object { name, .. } = kind {
        name.to_owned()
    } else {
        fallback.to_string()
    }
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Template)]
#[template(path = "guest/guest.trs")]
struct GuestRsTemplate {
    ops: BTreeMap<String, ExtensionOperation>,
}

impl GuestRsTemplate {
    fn should_borrow_input(&self, op: &str) -> bool {
        if let Some(op) = self.ops.get(op) {
            return !matches!(op.input, Kind::Void | Kind::Bool);
        }

        false
    }

    fn input_struct_name(&self, op: &str) -> String {
        let prefix = op.to_snake_case();

        if let Some(op) = self.ops.get(op) {
            return def_name(&op.input, &format!("{prefix}_input")).to_pascal_case();
        }

        "Invalid".to_string()
    }
}

impl RsTemplate for GuestRsTemplate {}

#[allow(clippy::struct_excessive_bools)]
#[derive(Template)]
#[template(path = "bridge/bridge.trs")]
struct BridgeRsTemplate {
    variables: Vec<String>,
}

impl RsTemplate for BridgeRsTemplate {}
pub struct RustBindgenResult {
    pub extension_wit: String,
    pub guest_rs: String,
    pub guest_wit: String,
    pub bridge_rs: String,
    pub bridge_wit: String,
    pub build_sh: String,
}

#[allow(clippy::too_many_lines)]
pub fn bindgen(extension_config: &HostExtensionConfig) -> anyhow::Result<RustBindgenResult> {
    let build_sh = BuildSh {
        name: extension_config.name_validated(),
        toolchain: extension_config.toolchain.clone().unwrap_or_default(),
    }
    .render()?;

    let ops = extension_config.ops.clone().unwrap_or_default();

    let extension_wit = ExtensionWitTemplate {}.render()?;

    let guest_rs = GuestRsTemplate { ops: ops.clone() }.render()?;

    let guest_wit = GuestWitTemplate {
        ops: extension_config.ops.clone().unwrap_or_default(),
    }
    .render()?;

    let bridge_rs = BridgeRsTemplate {
        variables: extension_config.variables.clone().unwrap_or_default(),
    }
    .render()?;

    let bridge_wit = BridgeWitTemplate {}.render()?;

    Ok(RustBindgenResult {
        extension_wit,
        guest_rs,
        guest_wit,
        bridge_rs,
        bridge_wit,
        build_sh,
    })
}
