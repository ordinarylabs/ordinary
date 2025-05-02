use std::collections::BTreeMap;

use heck::ToPascalCase;
use stencilr::{TemplateConfig, TemplateField};
use stewball::ModelConfig;

pub fn generate_template_renderers(
    template_config: TemplateConfig,
    model_config_map: &BTreeMap<String, ModelConfig>,
) -> (Vec<String>, String) {
    let mut structs = vec![];

    if let Some(fields) = template_config.fields {
        for field in fields {
            match field {
                TemplateField::Model { name, fields } => {
                    let prefix = format!(
                        "{}Template{}",
                        template_config.name.to_pascal_case(),
                        name.to_pascal_case()
                    );

                    let mut sub_structs = vec![];

                    let mut str_struct = format!("struct {} {{", &prefix);

                    if let Some(model_config) = model_config_map.get(&name) {
                        let mut model_field_map = BTreeMap::new();
                        let mut model_link_map = BTreeMap::new();

                        for model_field in model_config.fields.clone() {
                            model_field_map.insert(model_field.name.clone(), model_field.clone());
                        }

                        if let Some(links) = model_config.links.clone() {
                            for model_link in links.clone() {
                                model_link_map.insert(model_link.name.clone(), model_link.clone());
                            }
                        }

                        for template_field in fields {
                            if let Some(model_field) = model_field_map.get(&template_field.name) {
                                let (kind, sub_struct) =
                                    model_field.kind.to_stringified_type(&prefix);

                                if let Some((name, fields)) = sub_struct {
                                    let mut sub_struct = format!("struct {} {{", name);

                                    // todo: add the guts and make this whole thing recursive

                                    sub_struct = format!("{}\n}}", sub_struct);
                                    sub_structs.push(sub_struct);
                                }

                                str_struct =
                                    format!("{}\n  {}: {},", str_struct, template_field.name, kind);
                            }

                            if let Some(model_link) = model_link_map.get(&template_field.name) {
                                if let Some(model_config) = model_config_map.get(&model_link.model)
                                {
                                    let prefix =
                                        format!("{}{}", prefix, model_config.name.to_pascal_case());

                                    if model_link.limit == 1 {
                                        str_struct = format!(
                                            "{}\n  {}: {},",
                                            str_struct, template_field.name, prefix,
                                        );
                                    } else {
                                        str_struct = format!(
                                            "{}\n  {}: Vec<{}>,",
                                            str_struct, template_field.name, prefix,
                                        );
                                    }

                                    for model_field in model_config.fields.clone() {
                                        model_field_map
                                            .insert(model_field.name.clone(), model_field.clone());
                                    }

                                    if let Some(template_fields) = template_field.fields.clone() {
                                        for template_field in template_fields {
                                            if let Some(model_field) =
                                                model_field_map.get(&template_field.name)
                                            {
                                                let (kind, sub_struct) =
                                                    model_field.kind.to_stringified_type(&prefix);

                                                if let Some((name, fields)) = sub_struct {
                                                    let mut sub_struct =
                                                        format!("struct {} {{", name);

                                                    // todo: add the guts and make this whole thing recursive

                                                    sub_struct = format!("{}\n}}", sub_struct);
                                                    sub_structs.push(sub_struct);
                                                }

                                                // str_struct = format!(
                                                //     "{}\n  {}: {},",
                                                //     str_struct,
                                                //     template_field.name,
                                                //     kind
                                                // );
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    str_struct = format!("{}\n}}", str_struct);

                    for sub_struct in sub_structs {
                        str_struct = format!("{}\n\n{}", str_struct, sub_struct);
                    }

                    println!("{}", str_struct);
                }
                TemplateField::Integration {} => {}
                TemplateField::Static { fields } => {
                    let prefix =
                        format!("{}TemplateStatic", template_config.name.to_pascal_case(),);

                    let mut str_struct = format!("struct {} {{", &prefix);

                    for field in fields {
                        str_struct = format!("{}\n   {}: String,", str_struct, field.name);
                    }

                    str_struct = format!("{}\n}}", str_struct);

                    println!("static\n{}", str_struct);
                }
            }
        }
    }

    // setup structs, and render function
    (structs, String::new())
}
