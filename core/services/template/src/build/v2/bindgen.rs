// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use crate::query::structure::construct;
use anyhow::bail;
use askama::Template;
use hashbrown::HashMap;
use heck::{ToKebabCase, ToPascalCase, ToSnakeCase};
use ordinary_config::{
    AuthConfig, ContentDefinition, ErrorConfig, Global, ModelConfig, TemplateConfig,
};
use ordinary_types::{Field, Kind};
use std::fmt::Write;

pub const HOST_WIT: &str = include_str!("../../ffi/v2/host.wit");
pub const BINDGEN_CARGO_TOML: &str = include_str!("templates/bindgen/Freight.toml");

#[derive(Template)]
#[template(path = "bindgen.wit")]
struct BindgenWitTemplate<'a> {
    input: &'a Kind,
}

impl BindgenWitTemplate<'_> {
    pub fn record_defs(&self) -> String {
        let mut out = String::new();

        let input_field = Field {
            name: "input".to_string(),
            kind: self.input.clone(),
            ..Default::default()
        };

        Self::visit_field(&mut out, &input_field);

        out
    }

    fn visit_field(out: &mut String, field: &Field) {
        if let Kind::Object { name, fields } = &field.kind {
            let record_name = format!("o-{}", name.to_kebab_case());

            let _ = writeln!(out, "    record {record_name} {{");

            let mut nested_records = vec![];

            for field in fields {
                if let Kind::Object { name, .. } = &field.kind {
                    // object
                    let _ = writeln!(
                        out,
                        "        %{}: o-{},",
                        field.name.to_kebab_case(),
                        name.to_kebab_case()
                    );

                    let mut nested_out = String::new();
                    Self::visit_field(&mut nested_out, field);
                    nested_records.push(nested_out);
                } else if let Kind::List { kind, .. } = &field.kind {
                    // list of objects
                    if let Kind::Object { name, .. } = &**kind {
                        let _ = writeln!(
                            out,
                            "        %{}: list<o-{}>,",
                            field.name.to_kebab_case(),
                            name.to_kebab_case()
                        );

                        let mut nested_out = String::new();
                        Self::visit_field(
                            &mut nested_out,
                            &Field {
                                name: name.clone(),
                                kind: kind.as_ref().clone(),
                                ..Default::default()
                            },
                        );
                        nested_records.push(nested_out);
                    } else if let Some(wit_type) = kind.to_wit_type() {
                        // list of primitive types
                        let _ = writeln!(
                            out,
                            "        %{}: list<{wit_type}>,",
                            field.name.to_kebab_case()
                        );
                    }
                } else if let Some(wit_type) = field.kind.to_wit_type() {
                    // primitive type
                    let _ = writeln!(out, "        %{}: {wit_type},", field.name.to_kebab_case());
                }
            }

            let _ = writeln!(out, "    }}");

            for nested_record in nested_records {
                if !nested_record.is_empty() {
                    let _ = write!(out, "{nested_record}");
                }
            }
        }
    }
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Template)]
#[template(path = "bindgen/bindgen.trs")]
struct BindgenRsTemplate<'a> {
    has_content: bool,
    has_models: bool,
    has_fields: bool,
    has_globals: bool,
    has_error: bool,
    has_totp: bool,

    fields: &'a Vec<Field>,
}

impl BindgenRsTemplate<'_> {
    fn passed_as_blob(field_name: &str) -> bool {
        matches!(
            field_name,
            "globals" | "fields" | "content" | "models" | "params" | "error" | "totp"
        )
    }

    fn traverse_field(
        field: &Field,
        current_vec: &str,
        parent: &mut String,
        struct_names: &mut Vec<String>,
    ) {
        if let Kind::Object { name, fields } = &field.kind {
            let struct_name = format!("O{}", name.to_pascal_case());
            struct_names.push(struct_name.clone());

            let _ = writeln!(parent, "{}: {{", field.name);

            let nested_vec = "n_vec";
            let _ = writeln!(
                parent,
                "let {nested_vec} = {current_vec}.idx({}).as_vector();",
                field.idx
            );

            let mut substruct = format!("{struct_name} {{\n");

            for field in fields {
                Self::traverse_field(field, nested_vec, &mut substruct, struct_names);
            }

            let _ = writeln!(parent, "{substruct}}}\n    }},");
        } else if let Kind::List { kind } = &field.kind {
            if let Kind::Object { name, fields } = &**kind {
                let struct_name = format!("O{}", name.to_pascal_case());
                struct_names.push(struct_name.clone());

                let _ = writeln!(
                    parent,
                    "{}: {current_vec}.idx({}).as_vector().iter().map(|n| {{",
                    field.name, field.idx,
                );

                let nested_vec = "n_vec";
                let _ = writeln!(parent, "let {nested_vec} = n.as_vector();");

                let mut substruct = format!("{struct_name} {{\n");

                for field in fields {
                    Self::traverse_field(field, nested_vec, &mut substruct, struct_names);
                }

                let _ = writeln!(parent, "{substruct}}}\n   }}).collect::<Vec<_>>(),");
            } else if let Some(accessor) = kind.to_flexbuffer_accessor() {
                let _ = writeln!(
                    parent,
                    "{}: {current_vec}.idx({}).as_vector().iter().map(|n| n{}.into()).collect::<Vec<_>>(),",
                    field.name, field.idx, accessor
                );
            }
        } else if let Some(accessor) = field.kind.to_flexbuffer_accessor() {
            let _ = writeln!(
                parent,
                "{}: {current_vec}.idx({}){}.into(),",
                field.name, field.idx, accessor
            );
        }
    }

    pub fn field_structs(&self) -> (String, Vec<String>) {
        let mut out = String::new();
        let mut struct_names = vec![];

        for field in self.fields {
            if Self::passed_as_blob(field.name.as_str()) {
                let current_vec = format!("{}_vec", field.name.to_snake_case());

                let _ = writeln!(
                    out,
                    "    let {} = flexbuffers::Reader::get_root(root_vec.idx({}).as_blob().0)?.as_vector();",
                    current_vec, field.idx
                );

                let _ = writeln!(
                    out,
                    "    let {} = O{} {{",
                    field.name.to_snake_case(),
                    field.name.to_pascal_case()
                );

                if let Kind::Object { fields, .. } = &field.kind {
                    for field in fields {
                        Self::traverse_field(field, &current_vec, &mut out, &mut struct_names);
                    }
                }

                let _ = writeln!(out, "    }};");
            }
        }

        (out, struct_names)
    }

    pub fn input_struct(&self) -> String {
        let mut out = String::new();

        for field in self.fields {
            if Self::passed_as_blob(field.name.as_str()) {
                let _ = writeln!(out, "        {},", field.name.to_snake_case());
            } else if let Some(accessor) = field.kind.to_flexbuffer_accessor() {
                let _ = writeln!(
                    out,
                    "        {}: root_vec.idx({}){}.into(),",
                    field.name.to_snake_case(),
                    field.idx,
                    accessor
                );
            }
        }

        out
    }
}

pub fn bindgen(
    template_config: &TemplateConfig,
    content_defs: &HashMap<String, ContentDefinition>,
    model_configs: &HashMap<String, ModelConfig>,
    globals: Option<&Vec<Global>>,
    error_config: Option<&ErrorConfig>,
    auth_config: Option<&AuthConfig>,
) -> anyhow::Result<(String, String)> {
    let globals = if let Some(template_globals) = &template_config.globals
        && let Some(globals) = globals
    {
        Some(
            globals
                .iter()
                .filter_map(|g| {
                    if template_globals.contains(&g.name) {
                        Some(g.to_owned())
                    } else {
                        None
                    }
                })
                .collect::<Vec<Global>>(),
        )
    } else {
        None
    };

    let has_error = error_config
        .as_ref()
        .is_some_and(|e| e.template == template_config.name);
    let has_totp = auth_config
        .as_ref()
        .is_some_and(|ac| ac.mfa.totp.template == template_config.name);

    let (_, input_kind) = construct(
        globals.as_ref(),
        template_config,
        auth_config,
        model_configs,
        content_defs,
        has_error,
        has_totp,
    )?;

    let Kind::Object { fields, .. } = &input_kind else {
        bail!("impossible kind for top level input");
    };

    let has_content = template_config.content.is_some();
    let has_models = template_config.models.is_some();
    let has_fields = template_config.fields.is_some();
    let has_globals = template_config.globals.is_some();

    let bindgen_rs = BindgenRsTemplate {
        has_content,
        has_models,
        has_fields,
        has_globals,
        has_error,
        has_totp,

        fields,
    }
    .render()?;

    let bindgen_wit = BindgenWitTemplate { input: &input_kind }.render()?;

    Ok((bindgen_rs, bindgen_wit))
}

#[cfg(test)]
mod tests {
    use crate::build::v2::bindgen;
    use hashbrown::HashMap;
    use ordinary_config::{
        ContentDefinition, TemplateConfig, TemplateFfi, TemplateFfiSerialization,
        TemplateFfiVersion, TemplateField, TemplateRef, TemplateRefField,
    };
    use ordinary_test_utils::init_tracing_subscriber;
    use ordinary_types::{Field, Kind};
    use serde_json::{Value, json};

    #[test]
    fn test_bindgen_rs() -> anyhow::Result<()> {
        init_tracing_subscriber("template");

        let content_def = ContentDefinition {
            idx: 0,
            name: "first".into(),
            fields: vec![
                Field {
                    idx: 0,
                    name: "field_one".into(),
                    kind: Kind::String,
                    indexed: Some(true),
                    ..Default::default()
                },
                Field {
                    idx: 1,
                    name: "field_two".into(),
                    kind: Kind::Object {
                        name: "two".into(),
                        fields: vec![Field {
                            idx: 0,
                            name: "inner_one".into(),
                            kind: Kind::U8,
                            ..Default::default()
                        }],
                    },
                    ..Default::default()
                },
            ],
            lifecycle: None,
        };

        let mut content_defs = HashMap::new();
        content_defs.insert(content_def.name.clone(), content_def);

        let config = TemplateConfig {
            ffi: Some(TemplateFfi {
                version: TemplateFfiVersion::V2,
                serialization: TemplateFfiSerialization::FlexBufferVector,
            }),
            idx: Some(0),
            name: Some("test".into()),
            mime: Some("text/html".into()),
            route: Some("/test".into()),
            fields: Some(vec![
                TemplateField {
                    name: "test_str".into(),
                    kind: Kind::String,
                    value: Value::String("hi".into()),
                },
                TemplateField {
                    name: "test_list_str".into(),
                    kind: Kind::List {
                        kind: Box::new(Kind::String),
                    },
                    value: json!(["hi", "there"]),
                },
            ]),
            content: Some(vec![TemplateRef {
                idx: 0,
                name: "first".into(),
                fields: Some(vec![
                    TemplateRefField {
                        idx: 0,
                        name: "field_one".into(),
                        ..Default::default()
                    },
                    TemplateRefField {
                        idx: 1,
                        name: "field_two".into(),
                        fields: Some(vec![TemplateRefField {
                            idx: 0,
                            name: "inner_one".into(),
                            ..Default::default()
                        }]),
                        ..Default::default()
                    },
                ]),
                all: Some("all_content".into()),
                ..Default::default()
            }]),
            ..Default::default()
        };

        let (bindgen_rs, bindgen_wit) =
            bindgen(&config, &content_defs, &HashMap::new(), None, None, None)?;

        assert_eq!(
            bindgen_rs.split_whitespace().collect::<Vec<_>>().join(" "),
            GENERATED_BINDGEN_RS
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        );
        assert_eq!(
            bindgen_wit.split_whitespace().collect::<Vec<_>>().join(" "),
            GENERATED_BINDGEN_WIT
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        );

        Ok(())
    }

    // todo: a less ugly way to do this assert_eq test for generated output
    const GENERATED_BINDGEN_RS: &str = r#"#![cfg_attr(rustfmt, rustfmt_skip)]

wit_bindgen::generate!({
    path: "../bindgen.wit",
    world: "bindgen"
});

use crate::exports::ordinary::bindgen::input::{Guest, OInput};


use crate::exports::ordinary::bindgen::input::OContent;



use crate::exports::ordinary::bindgen::input::OFields;



struct BindgenComponent;

impl Guest for BindgenComponent {
    fn get(input: Vec<u8>) -> Result<OInput, String> {
        flexbuffer_vector_to_input(&input).map_err(|e| e.to_string())
    }
}

export!(BindgenComponent);

#[inline]
fn flexbuffer_vector_to_input(buffer: &[u8]) -> Result<OInput, Box<dyn std::error::Error>> {


    use crate::exports::ordinary::bindgen::input::OFirst;

    use crate::exports::ordinary::bindgen::input::OTwo;


    let root = flexbuffers::Reader::get_root(buffer)?;
    let root_vec = root.as_vector();

        let fields_vec = flexbuffers::Reader::get_root(root_vec.idx(4).as_blob().0)?.as_vector();
    let fields = OFields {
test_str: fields_vec.idx(0).as_str().into(),
test_list_str: fields_vec.idx(1).as_vector().iter().map(|n| n.as_str().into()).collect::<Vec<_>>(),
    };
    let content_vec = flexbuffers::Reader::get_root(root_vec.idx(5).as_blob().0)?.as_vector();
    let content = OContent {
all_content: content_vec.idx(0).as_vector().iter().map(|n| {
let n_vec = n.as_vector();
OFirst {
field_one: n_vec.idx(0).as_str().into(),
field_two: {
let n_vec = n_vec.idx(1).as_vector();
OTwo {
inner_one: n_vec.idx(0).as_u8().into(),
}
    },
}
   }).collect::<Vec<_>>(),
    };


    Ok(OInput {
        domain: root_vec.idx(0).as_str().into(),
        version: root_vec.idx(1).as_str().into(),
        canonical: root_vec.idx(2).as_str().into(),
        host: root_vec.idx(3).as_str().into(),
        fields,
        content,

    })
}"#;

    const GENERATED_BINDGEN_WIT: &str = r"package ordinary:bindgen@0.1.0;

interface input {
    record o-input {
        %domain: string,
        %version: string,
        %canonical: string,
        %host: string,
        %fields: o-fields,
        %content: o-content,
    }
    record o-fields {
        %test-str: string,
        %test-list-str: list<string>,
    }
    record o-content {
        %all-content: list<o-first>,
    }
    record o-first {
        %field-one: string,
        %field-two: o-two,
    }
    record o-two {
        %inner-one: u8,
    }

    get: func(input: list<u8>) -> result<o-input, string>;
}

world bindgen {
    export input;
}";
}
