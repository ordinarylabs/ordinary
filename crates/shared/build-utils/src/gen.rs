// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use heck::{ToKebabCase, ToPascalCase};
use ordinary_types::{Field, Kind};
use std::fmt::Write;

pub fn field_to_wit_records(out: &mut String, field: &Field, alias: Option<&str>) {
    if let Kind::Object { name, fields } = &field.kind {
        let record_name = format!("%{}", name.to_kebab_case());

        if let Some(alias) = alias {
            let _ = writeln!(out, "    type %{alias} = {record_name};");
        }

        let _ = writeln!(out, "    record {record_name} {{");

        let mut nested_records = vec![];

        for field in fields {
            if let Kind::Object { name, .. } = &field.kind {
                // object
                let _ = writeln!(
                    out,
                    "        %{}: %{},",
                    field.name.to_kebab_case(),
                    name.to_kebab_case()
                );

                let mut nested_out = String::new();
                field_to_wit_records(&mut nested_out, field, None);
                nested_records.push(nested_out);
            } else if let Kind::List { kind, .. } = &field.kind {
                // list of objects
                if let Kind::Object { name, .. } = &**kind {
                    let _ = writeln!(
                        out,
                        "        %{}: list<%{}>,",
                        field.name.to_kebab_case(),
                        name.to_kebab_case()
                    );

                    let mut nested_out = String::new();
                    field_to_wit_records(
                        &mut nested_out,
                        &Field {
                            name: name.clone(),
                            kind: kind.as_ref().clone(),
                            ..Default::default()
                        },
                        None,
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
    } else if let Kind::List { kind } = &field.kind {
        if let Kind::Object { name, .. } = &**kind {
            field_to_wit_records(
                out,
                &Field {
                    kind: *kind.to_owned(),
                    ..Default::default()
                },
                None,
            );

            let _ = writeln!(
                out,
                "    type %{} = list<%{}>;",
                field.name.to_kebab_case(),
                name.to_kebab_case()
            );
        } else if let Some(wit_type) = kind.to_wit_type() {
            let _ = writeln!(
                out,
                "    type %{} = list<{wit_type}>;",
                field.name.to_kebab_case()
            );
        }
    } else if let Some(wit_type) = field.kind.to_wit_type() {
        let _ = writeln!(
            out,
            "    type %{} = {wit_type};",
            field.name.to_kebab_case()
        );
    }
}

pub fn field_to_flexbuffer_accessor(
    field: &Field,
    current_vec: &str,
    parent: &mut String,
    struct_names: &mut Vec<String>,
) {
    if let Kind::Object { name, fields } = &field.kind {
        let struct_name = name.to_pascal_case().clone();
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
            field_to_flexbuffer_accessor(field, nested_vec, &mut substruct, struct_names);
        }

        let _ = writeln!(parent, "{substruct}}}\n    }},");
    } else if let Kind::List { kind } = &field.kind {
        if let Kind::Object { name, fields } = &**kind {
            let struct_name = name.to_pascal_case().clone();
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
                field_to_flexbuffer_accessor(field, nested_vec, &mut substruct, struct_names);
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
