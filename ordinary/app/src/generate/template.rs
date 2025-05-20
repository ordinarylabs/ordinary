use std::collections::BTreeMap;

use configinator::{ContentDefinition, ModelConfig, TemplateConfig, TemplateRef, TemplateRefField};
use heck::ToPascalCase;
use notatype::{Field, Kind};

const BASE_SERVER: &'static str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/static/server.rs"));

/// returns (struct_def_internals, instantiation/runtime parse, additional_structs)
fn build_ref_fields(
    base_name: &String,
    ref_fields: &Vec<TemplateRefField>,
    fields: &Vec<Field>,
    idx_chain: Vec<u8>,
) -> (String, String, Vec<String>) {
    let mut field_map = BTreeMap::new();

    for field in fields {
        field_map.insert(field.name.clone(), field.clone());
    }

    let mut def_fields = String::new();
    let mut instance_fields = String::new();

    let mut additional_structs = vec![];

    for ref_field in ref_fields {
        let mut idx_chain = idx_chain.clone();
        idx_chain.push(ref_field.idx);

        if let Some(field) = field_map.get(&ref_field.name) {
            if let Some(sub_fields) = &ref_field.fields {
                match &field.kind {
                    Kind::List { kind } => {
                        // todo: handle list of objects
                    }
                    Kind::Object { name, fields } => {
                        let struct_name = format!("{}{}", base_name, name).to_pascal_case();

                        let (sub_def_fields, sub_instance_fields, sub_additional_structs) =
                            build_ref_fields(&struct_name, &sub_fields, &fields, idx_chain);

                        for additional_struct in sub_additional_structs {
                            additional_structs.push(additional_struct);
                        }

                        let struct_def = format!(
                            r#"struct {}<'a> {{{}
}}"#,
                            struct_name, sub_def_fields
                        );

                        additional_structs.push(struct_def);
                        def_fields =
                            format!("{}\n  {}: {}<'a>,", def_fields, field.name, struct_name);

                        instance_fields = format!(
                            r#"{}
    {}: {} {{{}
}}"#,
                            instance_fields, field.name, struct_name, sub_instance_fields,
                        );
                    }
                    _ => {
                        // todo: error
                    }
                }
            } else {
                match &field.kind {
                    Kind::Object { name, fields } => {
                        // todo: error
                    }
                    _ => {
                        let (t, _) = field.kind.to_stringified_type_w_lifetime(&base_name, "a");
                        def_fields = format!("{}\n  {}: {},", def_fields, field.name, t);

                        let mut root_access = format!("root.as_vector()");

                        for (i, idx) in idx_chain.iter().enumerate() {
                            if i < idx_chain.len() - 1 {
                                root_access = format!("{}.idx({}).as_vector()", root_access, idx)
                            } else {
                                if let Some(accessor) = field.kind.to_flexbuffer_accessor() {
                                    root_access =
                                        format!("{}.idx({}){}", root_access, idx, accessor);
                                } else {
                                    if let Kind::List { kind } = &field.kind {
                                        if let Some(accessor) = kind.to_flexbuffer_accessor() {
                                            root_access = format!(
                                                "{}.idx({}).as_vector().iter().map(|v| v{}).collect()",
                                                root_access, idx, accessor
                                            );
                                        } else {
                                            // todo: error
                                        }
                                    } else {
                                        // todo: error
                                    }
                                }
                            }
                        }

                        instance_fields =
                            format!("{}\n   {}: {},", instance_fields, field.name, root_access);
                    }
                }
            }
        } else {
            // todo: error
        }
    }

    (def_fields, instance_fields, additional_structs)
}

/// returns (struct_defs, instantiation/runtime parse)
fn build_content_struct_for_ref(
    template_name: &String,
    template_ref: &TemplateRef,
    content_def: &ContentDefinition,
    idx_chain: Vec<u8>,
) -> (String, String, String) {
    let mut str_struct_defs = String::new();

    let struct_name = format!(
        "{}TemplateContent{}",
        template_name.to_pascal_case(),
        content_def.name.to_pascal_case()
    );

    let (struct_def_fields, struct_instance_fields, additional_struct_defs) = build_ref_fields(
        &struct_name,
        &template_ref.fields,
        &content_def.fields,
        idx_chain,
    );

    for struct_def in additional_struct_defs {
        str_struct_defs = format!("{}\n{}", str_struct_defs, struct_def);
    }

    let struct_def = format!(
        r#"struct {}<'a> {{{}
}}"#,
        struct_name, struct_def_fields,
    );

    let struct_instantiation = format!(
        r#" {}: {} {{{}
}},"#,
        template_ref.name,
        struct_name.to_pascal_case(),
        struct_instance_fields
    );

    str_struct_defs = format!("{}\n{}", str_struct_defs, struct_def);

    (struct_name, str_struct_defs, struct_instantiation)
}

fn build_link_fields(
    template_ref: &TemplateRef,
    model_config_map: &BTreeMap<String, ModelConfig>,
) -> (String, String, Vec<String>) {
    let mut def_fields = String::new();
    let mut instance_fields = String::new();
    let mut additional_struct_defs = vec![];

    (def_fields, instance_fields, additional_struct_defs)
}

fn build_model_struct_for_ref(
    template_name: &String,
    template_ref: &TemplateRef,
    model_config: &ModelConfig,
    model_config_map: &BTreeMap<String, ModelConfig>,
    idx_chain: Vec<u8>,
) -> (String, String, String) {
    let mut str_struct_defs = String::new();

    let struct_name = format!(
        "{}TemplateModels{}",
        template_name.to_pascal_case(),
        model_config.name.to_pascal_case()
    );

    let (struct_def_fields, struct_instance_fields, additional_struct_defs) = build_ref_fields(
        &struct_name,
        &template_ref.fields,
        &model_config.fields,
        idx_chain,
    );

    for struct_def in additional_struct_defs {
        str_struct_defs = format!("{}\n{}", str_struct_defs, struct_def);
    }

    let (link_def_fields, link_instance_fields, link_additional_struct_defs) =
        build_link_fields(template_ref, model_config_map);

    for struct_def in link_additional_struct_defs {
        str_struct_defs = format!("{}\n{}", str_struct_defs, struct_def);
    }

    let struct_def = format!(
        r#"struct {}<'a> {{{}{}
}}"#,
        struct_name, struct_def_fields, link_def_fields
    );

    let struct_instantiation = format!(
        r#" {}: {} {{{}{}
}},"#,
        template_ref.name,
        struct_name.to_pascal_case(),
        struct_instance_fields,
        link_instance_fields,
    );

    str_struct_defs = format!("{}\n{}", str_struct_defs, struct_def);

    (struct_name, str_struct_defs, struct_instantiation)
}

pub fn generate_template_renderers(
    file_name: &String,
    template_config: TemplateConfig,
    content_def_map: &BTreeMap<String, ContentDefinition>,
    model_config_map: &BTreeMap<String, ModelConfig>,
    global_vars: BTreeMap<String, String>,
) -> (String, String) {
    let mut structs = vec![];
    let mut top_level_fields = vec![];
    let mut filled_structs = vec![];

    if let Some(content_refs) = template_config.content {
        let struct_name = format!("{}TemplateContent", template_config.name.to_pascal_case());
        let mut base_struct_def = format!("struct {}<'a> {{", struct_name);

        let mut content_ref_instantiations = String::new();

        for content_ref in content_refs {
            let idx_chain = vec![content_ref.idx];

            if let Some(content_def) = content_def_map.get(&content_ref.name) {
                let (struct_name, str_struct_defs, struct_instantiation) =
                    build_content_struct_for_ref(
                        &template_config.name,
                        &content_ref,
                        content_def,
                        idx_chain,
                    );

                content_ref_instantiations =
                    format!("{}\n{}", content_ref_instantiations, struct_instantiation);

                base_struct_def = format!(
                    "{}\n {}: {}<'a>",
                    base_struct_def, content_ref.name, struct_name
                );
                structs.push(str_struct_defs);
            }
        }

        base_struct_def = format!("{}\n}}", base_struct_def);

        structs.push(base_struct_def);

        filled_structs.push(format!(
            r#"let content = {} {{
    {}
}};"#,
            struct_name, content_ref_instantiations
        ));

        top_level_fields.push(("content".into(), format!("{}<'a>", struct_name)));
    }

    if let Some(model_refs) = template_config.models {
        let struct_name = format!("{}TemplateModels", template_config.name.to_pascal_case());
        let mut base_struct_def = format!("struct {}<'a> {{", struct_name);

        let mut model_ref_instantiations = String::new();

        for model_ref in model_refs {
            let idx_chain = vec![model_ref.idx];

            if let Some(model_def) = model_config_map.get(&model_ref.name) {
                let (struct_name, str_struct_defs, struct_instantiation) =
                    build_model_struct_for_ref(
                        &template_config.name,
                        &model_ref,
                        model_def,
                        model_config_map,
                        idx_chain,
                    );

                model_ref_instantiations =
                    format!("{}\n{}", model_ref_instantiations, struct_instantiation);

                base_struct_def = format!(
                    "{}\n {}: {}<'a>",
                    base_struct_def, model_ref.name, struct_name
                );
                structs.push(str_struct_defs);
            }
        }

        base_struct_def = format!("{}\n}}", base_struct_def);

        structs.push(base_struct_def);

        filled_structs.push(format!(
            r#"let models = {} {{
    {}
}};"#,
            struct_name, model_ref_instantiations
        ));

        top_level_fields.push(("models".into(), format!("{}<'a>", struct_name)));
    }

    // if let Some(models) = template_config.models {
    //     for model in models {
    //         let name = model.name;
    //         let fields = model.fields;
    //         let prefix = format!(
    //             "{}Template{}",
    //             template_config.name.to_pascal_case(),
    //             name.to_pascal_case()
    //         );

    //         top_level_fields.push((name.clone(), prefix.clone()));

    //         let mut str_struct = format!("struct {} {{", &prefix);

    //         if let Some(model_config) = model_config_map.get(&name) {
    //             let mut model_field_map = BTreeMap::new();
    //             let mut model_link_map = BTreeMap::new();

    //             for model_field in model_config.fields.clone() {
    //                 model_field_map.insert(model_field.name.clone(), model_field.clone());
    //             }

    //             if let Some(links) = model_config.links.clone() {
    //                 for model_link in links.clone() {
    //                     model_link_map.insert(model_link.name.clone(), model_link.clone());
    //                 }
    //             }

    //             for template_field in fields {
    //                 if let Some(model_field) = model_field_map.get(&template_field.name) {
    //                     let (kind, sub_struct) = model_field.kind.to_stringified_type(&prefix);

    //                     if let Some((name, fields)) = sub_struct {
    //                         let mut sub_struct = format!("struct {} {{", name);

    //                         // todo: add the guts and make this whole thing recursive

    //                         sub_struct = format!("{}\n}}", sub_struct);
    //                         structs.push(sub_struct);
    //                     }

    //                     str_struct =
    //                         format!("{}\n  {}: {},", str_struct, template_field.name, kind);
    //                 }

    //                 if let Some(model_link) = model_link_map.get(&template_field.name) {
    //                     if let Some(model_config) = model_config_map.get(&model_link.model) {
    //                         let struct_name =
    //                             format!("{}{}", prefix, model_config.name.to_pascal_case());

    //                         if model_link.limit == 1 {
    //                             str_struct = format!(
    //                                 "{}\n  {}: {},",
    //                                 str_struct, template_field.name, struct_name,
    //                             );
    //                         } else {
    //                             str_struct = format!(
    //                                 "{}\n  {}: Vec<{}>,",
    //                                 str_struct, template_field.name, struct_name,
    //                             );
    //                         }

    //                         let mut sub_struct = format!("struct {} {{", struct_name);

    //                         for model_field in model_config.fields.clone() {
    //                             model_field_map
    //                                 .insert(model_field.name.clone(), model_field.clone());
    //                         }

    //                         if let Some(template_fields) = template_field.fields.clone() {
    //                             for template_field in template_fields {
    //                                 if let Some(model_field) =
    //                                     model_field_map.get(&template_field.name)
    //                                 {
    //                                     let (kind, nested_struct) =
    //                                         model_field.kind.to_stringified_type(&prefix);

    //                                     sub_struct = format!(
    //                                         "{}\n  {}: {},",
    //                                         sub_struct, template_field.name, kind
    //                                     );

    //                                     if let Some((name, fields)) = nested_struct {
    //                                         let mut nested_struct = format!("struct {} {{", name);

    //                                         // todo: add the guts and make this whole thing recursive

    //                                         nested_struct = format!("{}\n}}", nested_struct);
    //                                         structs.push(nested_struct);
    //                                     }
    //                                 }
    //                             }
    //                         }

    //                         sub_struct = format!("{}\n}}", sub_struct);
    //                         structs.push(sub_struct);
    //                     }
    //                 }
    //             }
    //         }

    //         str_struct = format!("{}\n}}", str_struct);

    //         structs.push(str_struct);
    //     }
    // }

    if let Some(globals) = template_config.globals {
        let prefix = format!("{}TemplateGlobals", template_config.name.to_pascal_case());

        top_level_fields.push(("globals".to_string(), prefix.clone()));

        let mut str_struct_def = format!("struct {} {{", &prefix);
        let mut str_struct_fill = format!("let globals = {} {{", &prefix);

        for global in globals {
            str_struct_def = format!("{}\n   {}: &'static str,", str_struct_def, global);

            if let Some(value) = global_vars.get(&global) {
                str_struct_fill =
                    format!("{}\n      {}: r#\"{}\"#,", str_struct_fill, global, value);
            }
        }

        str_struct_def = format!("{}\n}}", str_struct_def);
        str_struct_fill = format!("{}\n    }};", str_struct_fill);

        structs.push(str_struct_def);
        filled_structs.push(str_struct_fill);
    };

    if let Some(fields) = template_config.fields {
        let prefix = format!("{}TemplateFields", template_config.name.to_pascal_case());

        top_level_fields.push(("template".to_string(), prefix.clone()));

        let mut str_struct_def = format!("struct {} {{", &prefix);
        let mut str_struct_fill = format!("let template = {} {{", &prefix);

        for field in fields {
            str_struct_def = format!("{}\n   {}: &'static str,", str_struct_def, field.name);
            str_struct_fill = format!(
                "{}\n      {}: r#\"{}\"#,",
                str_struct_fill, field.name, field.value
            );
        }

        str_struct_def = format!("{}\n}}", str_struct_def);
        str_struct_fill = format!("{}\n    }};", str_struct_fill);

        structs.push(str_struct_def);
        filled_structs.push(str_struct_fill);
    }

    let mut str_structs = String::new();
    let mut str_filled_structs = String::new();

    for str_struct in structs {
        str_structs = format!("{}{}\n", str_structs, str_struct);
    }

    for str_filled_struct in filled_structs {
        str_filled_structs = format!("  {}{}\n", str_filled_structs, str_filled_struct);
    }

    let mut top_level_interior = "\n".to_string();
    let mut guts = String::new();

    for (field_name, struct_name) in top_level_fields {
        top_level_interior = format!("{}  {}: {},\n", top_level_interior, field_name, struct_name);
        guts = format!("{}        {},\n", guts, field_name);
    }

    let server = format!(
        r#"{}
{}

#[derive(Template)]
#[template(path = "{}")]
struct {}Template<'a> {{{}}}

fn main() -> Result<(), Box<dyn std::error::Error>> {{
    let args: Option<Vec<u8>> = recv_in()?;

    let root = match args {{
        Some(args) => args,
        None => {{
            let root = flexbuffers::Builder::default();
            root.view().to_vec()
        }}
    }};

    let root = flexbuffers::Reader::get_root(&root[..])?;

    {}

    let rendered = {}Template {{
{}
    }}.render()?;

    send_out(Some(rendered.as_bytes().to_vec()))
}}
"#,
        BASE_SERVER,
        str_structs,
        file_name,
        &template_config.name.to_pascal_case(),
        &top_level_interior,
        &str_filled_structs,
        &template_config.name.to_pascal_case(),
        &guts,
    );

    let client = format!(
        r#"{}

#[derive(Template)]
#[template(path = "{}")]
struct {}Template {{{}}}

#[wasm_bindgen]
pub fn render_{}(args: Option<Vec<u8>>) -> String {{
    {}

    {}Template {{
{}
    }}.render().unwrap()
}}
"#,
        str_structs,
        file_name,
        &template_config.name.to_pascal_case(),
        &top_level_interior,
        &template_config.name,
        &str_filled_structs,
        &template_config.name.to_pascal_case(),
        &guts,
    );

    (server, client)
}
