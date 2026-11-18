// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use heck::{ToKebabCase, ToPascalCase, ToSnakeCase};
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

fn collect_nested_struct_names(kind: &Kind, names: &mut Vec<String>) {
    if let Kind::Object { name, fields } = kind {
        names.push(name.to_pascal_case());

        for field in fields {
            collect_nested_struct_names(&field.kind, names);
        }
    } else if let Kind::List { kind } = kind {
        collect_nested_struct_names(kind, names);
    }
}

#[must_use]
pub fn flexbuffer_to_nested_structs(kind: &Kind) -> (String, Vec<String>) {
    let mut out = String::new();
    let mut struct_names = vec![];

    if let Kind::Object { fields, .. } = &kind {
        let _ = writeln!(out, "    let args_vec = args.as_vector();");

        for field in fields {
            if let Kind::Object { name, fields, .. } = &field.kind {
                let struct_name = name.to_pascal_case();
                struct_names.push(struct_name.clone());

                let current_vec = format!("{}_vec", field.name.to_snake_case());
                let _ = writeln!(
                    out,
                    "    let {current_vec} = args_vec.idx({}).as_vector();",
                    field.idx
                );

                let _ = writeln!(
                    out,
                    "    let {} = {struct_name} {{",
                    field.name.to_snake_case(),
                );

                for field in fields {
                    field_to_flexbuffer_accessor(field, &current_vec, &mut out, &mut struct_names);
                }

                let _ = writeln!(out, "    }};");
            } else if let Kind::List { kind } = &field.kind {
                collect_nested_struct_names(kind, &mut struct_names);
            }
        }
    } else if let Kind::List { kind } = kind {
        collect_nested_struct_names(kind, &mut struct_names);
    }

    (out, struct_names)
}

#[must_use]
pub fn flexbuffer_to_struct(kind: Kind, type_prefix: &str, uuid_tuple: bool) -> String {
    let mut out = String::new();

    if let Kind::Object { fields, name } = kind {
        let _ = writeln!(out, "{type_prefix}{} {{", name.to_pascal_case());

        for field in fields {
            if let Kind::Object { .. } = field.kind {
                let _ = writeln!(out, "        {},", field.name.to_snake_case());
            } else if let Kind::List { kind } = field.kind {
                let _ = writeln!(
                    out,
                    "        {}: args_vec.idx({}).as_vector().iter().map(|args| {{",
                    field.name.to_snake_case(),
                    field.idx
                );
                let _ = writeln!(out, "let args_vec = args.as_vector();");
                if uuid_tuple {
                    let _ = writeln!(out, "(args_vec.idx(0).as_blob().0.to_vec(),");
                }
                let _ = writeln!(out, "{}", flexbuffer_to_struct(*kind, type_prefix, false));
                if uuid_tuple {
                    let _ = writeln!(out, ")");
                }
                let _ = writeln!(out, "}}).collect::<Vec<_>>()");
            } else if let Some(accessor) = field.kind.to_flexbuffer_accessor() {
                let _ = writeln!(
                    out,
                    "        {}: args_vec.idx({}){}.into(),",
                    field.name.to_snake_case(),
                    field.idx,
                    accessor
                );
            }
        }

        let _ = writeln!(out, "}}");
    } else if let Kind::List { kind } = kind {
        let _ = writeln!(out, "args_vec.iter().map(|args| {{");
        let _ = writeln!(out, "let args_vec = args.as_vector();");
        if uuid_tuple {
            let _ = writeln!(out, "(args_vec.idx(0).as_blob().0.to_vec(),");
        }
        let _ = writeln!(out, "{}", flexbuffer_to_struct(*kind, type_prefix, false));
        if uuid_tuple {
            let _ = writeln!(out, ")");
        }
        let _ = writeln!(out, "}}).collect::<Vec<_>>()");
    } else if let Some(accessor) = kind.to_flexbuffer_accessor() {
        let _ = writeln!(out, "args{accessor}.into()");
    } else if let Kind::Void = kind {
        let _ = writeln!(out, "ordinary::guest::types::Void::Void");
    }

    out
}

pub fn flexbuffer_object_builder(
    out: &mut String,
    mut fields: Vec<Field>,
    name: &str,
    parent: &str,
    nest_chain: &Vec<String>,
) {
    fields.sort_by_key(|f| f.idx);

    let object_name = name.to_snake_case();
    let object_vec = format!("{object_name}_vec");

    let mut chain = String::new();

    for nest in nest_chain {
        let _ = write!(chain, "{nest}.");
    }

    let _ = writeln!(out, "let mut {object_vec} = {parent}.start_vector();\n");

    for field in fields {
        let field_name = field.name.to_snake_case();

        let mut nest_chain = nest_chain.clone();
        nest_chain.push(field_name.clone());

        match &field.kind {
            Kind::Object { fields, name } => {
                flexbuffer_object_builder(out, fields.clone(), name, &object_vec, &nest_chain);
            }
            Kind::List { kind } => {
                flexbuffer_list_builder(out, kind, &field_name, &object_vec, &nest_chain);
            }
            Kind::String | Kind::Json | Kind::Markdown | Kind::Url => {
                let _ = writeln!(out, "{object_vec}.push({chain}{field_name}.as_str());");
            }
            Kind::Uuid | Kind::Blob => {
                let _ = writeln!(
                    out,
                    "{object_vec}.push(flexbuffers::Blob({chain}{field_name}.as_ref()));"
                );
            }
            Kind::Ref { .. } | Kind::Void => {
                let _ = writeln!(out, "{object_vec}.push(());");
            }
            _ => {
                let _ = writeln!(out, "{object_vec}.push({chain}{field_name});");
            }
        }
    }

    let _ = writeln!(out, "{object_vec}.end_vector();");
}

pub fn flexbuffer_list_builder(
    out: &mut String,
    kind: &Kind,
    name: &str,
    parent: &str,
    nest_chain: &Vec<String>,
) {
    let list_name = name.to_snake_case();
    let list_vec = format!("{list_name}_vec");

    let mut chain = String::new();

    for nest in nest_chain {
        let _ = write!(chain, "{nest}.");
    }

    chain.pop();

    let _ = writeln!(out, "let mut {list_vec} = {parent}.start_vector();\n");
    let _ = writeln!(out, "for item in {chain}.iter() {{");

    match kind {
        Kind::Object { fields, name } => {
            flexbuffer_object_builder(out, fields.clone(), name, &list_vec, &vec!["item".into()]);
        }
        Kind::List { kind } => {
            flexbuffer_list_builder(
                out,
                kind,
                &format!("{list_name}_list"),
                &list_vec,
                &vec!["item".into()],
            );
        }
        Kind::String | Kind::Json | Kind::Markdown | Kind::Url => {
            let _ = writeln!(out, "{list_vec}.push(item.as_str());");
        }
        Kind::Uuid | Kind::Blob => {
            let _ = writeln!(out, "{list_vec}.push(flexbuffers::Blob(item.as_ref()));");
        }
        Kind::Ref { .. } | Kind::Void => {
            let _ = writeln!(out, "{list_vec}.push(());");
        }
        _ => {
            let _ = writeln!(out, "{list_vec}.push(*item);");
        }
    }

    let _ = writeln!(out, "}}\n{list_vec}.end_vector();");
}

#[must_use]
pub fn flexbuffer_builder(kind: &Kind, base_name: &str, nest_chain: &Vec<String>) -> String {
    let mut out = String::new();

    match kind {
        Kind::Object { fields, name } => {
            flexbuffer_object_builder(&mut out, fields.clone(), name, "builder", nest_chain);
        }
        Kind::List { kind } => {
            flexbuffer_list_builder(&mut out, kind, "list", "builder", &vec![base_name.into()]);
        }
        Kind::String | Kind::Json | Kind::Markdown | Kind::Url => {
            let _ = writeln!(out, "builder.build_singleton({base_name}.as_str());");
        }
        Kind::Uuid | Kind::Blob => {
            let _ = writeln!(
                out,
                "builder.build_singleton(flexbuffers::Blob({base_name}.as_ref()));"
            );
        }
        Kind::Ref { .. } | Kind::Void => {
            let _ = writeln!(out, "builder.build_singleton(());");
        }
        _ => {
            let _ = writeln!(out, "builder.build_singleton(*{base_name});");
        }
    }

    out
}
