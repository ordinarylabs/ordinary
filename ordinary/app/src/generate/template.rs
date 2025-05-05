use std::collections::BTreeMap;

use heck::ToPascalCase;
use stencilr::{TemplateConfig, TemplateField};
use stewball::ModelConfig;

const BASE_SERVER: &'static str = r#"
/// generated
use std::error::Error;
use askama::Template;

unsafe extern "C" {
    fn host_get_input() -> i64;
    fn host_set_output(ptr: i32, len: i32) -> i32;
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut buf: Vec<u8> = Vec::with_capacity(len);

    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);

    ptr
}

pub fn recv_in() -> Result<Option<Vec<u8>>, Box<dyn Error>> {
    let input = unsafe { host_get_input() };

    if input == 0 {
        return Ok(None);
    }

    let input_ptr = (input >> 32) as i32;
    let input_len = input as i32;

    let input = unsafe {
        Vec::from_raw_parts(input_ptr as *mut u8, input_len as usize, input_len as usize)
    };

    Ok(Some(input))
}

pub fn send_out(output: Option<Vec<u8>>) -> Result<(), Box<dyn Error>> {
    let res = match output {
        Some(mut output) => {
            let output_len = output.len();
            let output_ptr = output.as_mut_ptr();

            std::mem::forget(output);
            unsafe { host_set_output(output_ptr as i32, output_len as i32) }
        }
        None => unsafe { host_set_output(1, 0) },
    };

    if res == 1 {
        Ok(())
    } else {
        Err("failed to write to output".into())
    }
}
"#;

pub fn generate_template_renderers(
    file_name: &String,
    template_config: TemplateConfig,
    model_config_map: &BTreeMap<String, ModelConfig>,
) -> (String, String) {
    let mut structs = vec![];
    let mut top_level_fields = vec![];
    let mut filled_structs = vec![];

    if let Some(fields) = template_config.fields {
        for field in fields {
            match field {
                TemplateField::Model { name, fields } => {
                    let prefix = format!(
                        "{}Template{}",
                        template_config.name.to_pascal_case(),
                        name.to_pascal_case()
                    );

                    top_level_fields.push((name.clone(), prefix.clone()));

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
                                    structs.push(sub_struct);
                                }

                                str_struct =
                                    format!("{}\n  {}: {},", str_struct, template_field.name, kind);
                            }

                            if let Some(model_link) = model_link_map.get(&template_field.name) {
                                if let Some(model_config) = model_config_map.get(&model_link.model)
                                {
                                    let struct_name =
                                        format!("{}{}", prefix, model_config.name.to_pascal_case());

                                    if model_link.limit == 1 {
                                        str_struct = format!(
                                            "{}\n  {}: {},",
                                            str_struct, template_field.name, struct_name,
                                        );
                                    } else {
                                        str_struct = format!(
                                            "{}\n  {}: Vec<{}>,",
                                            str_struct, template_field.name, struct_name,
                                        );
                                    }

                                    let mut sub_struct = format!("struct {} {{", struct_name);

                                    for model_field in model_config.fields.clone() {
                                        model_field_map
                                            .insert(model_field.name.clone(), model_field.clone());
                                    }

                                    if let Some(template_fields) = template_field.fields.clone() {
                                        for template_field in template_fields {
                                            if let Some(model_field) =
                                                model_field_map.get(&template_field.name)
                                            {
                                                let (kind, nested_struct) =
                                                    model_field.kind.to_stringified_type(&prefix);

                                                sub_struct = format!(
                                                    "{}\n  {}: {},",
                                                    sub_struct, template_field.name, kind
                                                );

                                                if let Some((name, fields)) = nested_struct {
                                                    let mut nested_struct =
                                                        format!("struct {} {{", name);

                                                    // todo: add the guts and make this whole thing recursive

                                                    nested_struct =
                                                        format!("{}\n}}", nested_struct);
                                                    structs.push(nested_struct);
                                                }
                                            }
                                        }
                                    }

                                    sub_struct = format!("{}\n}}", sub_struct);
                                    structs.push(sub_struct);
                                }
                            }
                        }
                    }

                    str_struct = format!("{}\n}}", str_struct);

                    structs.push(str_struct);
                }
                TemplateField::Integration {} => {}
                TemplateField::Fixed { fields } => {
                    let prefix = format!("{}TemplateFixed", template_config.name.to_pascal_case());

                    top_level_fields.push(("fixed".to_string(), prefix.clone()));

                    let mut str_struct_def = format!("struct {} {{", &prefix);
                    let mut str_struct_fill = format!("let fixed = {} {{", &prefix);

                    for field in fields {
                        str_struct_def =
                            format!("{}\n   {}: &'static str,", str_struct_def, field.name);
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
            }
        }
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
struct {}Template {{{}}}

fn main() -> Result<(), Box<dyn std::error::Error>> {{
    let args: Option<Vec<u8>> = recv_in()?;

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
