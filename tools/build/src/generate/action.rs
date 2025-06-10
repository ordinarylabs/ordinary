use std::collections::{BTreeMap, BTreeSet};

use configinator::{
    ActionAccessAuthOps, ActionAccessModelOps, ActionAccessPermission, ActionConfig, ActionTrigger,
    AuthConfig, ContentDefinition, ModelConfig,
};

use heck::ToPascalCase;
use notatype::{Field, Kind};

const BINDINGS: &'static str = r#"
/// generated

use std::error::Error;

#[unsafe(no_mangle)]
pub unsafe extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut buf: Vec<u8> = Vec::with_capacity(len);

    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);

    ptr
}
"#;

fn struct_to_vec_push(parent_name: String, name: String, mut fields: Vec<Field>) -> String {
    let mut block = format!("let mut {}_vec = {}.start_vector();", name, parent_name);

    fields.sort_by(|a, b| a.idx.cmp(&b.idx));

    for field in fields {
        match field.kind {
            notatype::Kind::Object { name, fields } => {}
            notatype::Kind::List { kind } => {}
            notatype::Kind::Enum { name: _, opts } => {
                block = format!("{}\n{}_vec.push({}.{});", block, name, name, field.name);
            }
            notatype::Kind::Uuid => {
                block = format!(
                    "{}\n{}_vec.push(&{}.{}[..]);",
                    block, name, name, field.name
                );
            }
            _ => {
                block = format!("{}\n{}_vec.push({}.{});", block, name, name, field.name);
            }
        }
    }

    block = format!("{}\n{}_vec.end_vector();", block, name);

    block
}

fn flex_to_struct_fill(arg: bool, name: String, fields: Vec<Field>) -> String {
    let mut struct_fill = String::new();

    for field in fields {
        let (_, nested_struct) = field.kind.to_stringified_type(&name);

        if let Some((nested_name, nested_fields)) = nested_struct {
            let filled_struct = flex_to_struct_fill(arg, nested_name.clone(), nested_fields);

            // todo: handle lists
            struct_fill = format!("{}  {}: {},\n", struct_fill, field.name, filled_struct)
        } else {
            let accessor = field.kind.to_flexbuffer_accessor().unwrap();
            struct_fill = format!(
                "{}  {}: {}.as_vector().idx({}){}.into(),\n",
                struct_fill,
                field.name,
                if arg { "args" } else { "claims" },
                field.idx,
                accessor
            )
        }
    }

    struct_fill = format!("{} {{\n{}}}\n", name.to_pascal_case(), struct_fill);

    struct_fill
}

fn fields_to_struct(name: String, fields: Vec<Field>) -> (String, Vec<String>) {
    let mut struct_def = String::new();
    let mut nested_structs = vec![];

    for field in fields {
        let (type_name, nested_struct) = field.kind.to_stringified_type(&name);

        if let Some((nested_name, nested_fields)) = nested_struct {
            let (nested_struct_def, double_nested_defs) =
                fields_to_struct(nested_name.clone(), nested_fields);
            nested_structs.push(nested_struct_def);

            for double_nest in double_nested_defs {
                nested_structs.push(double_nest);
            }

            struct_def = format!("{}  pub {}: {},\n", struct_def, field.name, nested_name)
        } else {
            struct_def = format!("{}  pub {}: {},\n", struct_def, field.name, type_name)
        }
    }

    struct_def = format!(
        "pub struct {} {{\n{}}}\n",
        name.to_pascal_case(),
        struct_def
    );
    (struct_def, nested_structs)
}

fn fields_to_struct_lifetime(name: String, fields: Vec<Field>) -> (String, Vec<String>) {
    let mut struct_def = String::new();
    let mut nested_structs = vec![];

    let mut needs_lifetime = false;

    for field in fields {
        let (type_name, nested_struct) = field.kind.to_stringified_type_w_lifetime(&name, "a");

        if let Some((nested_name, nested_fields)) = nested_struct {
            let (nested_struct_def, double_nested_defs) =
                fields_to_struct_lifetime(nested_name.clone(), nested_fields);
            nested_structs.push(nested_struct_def);

            for double_nest in double_nested_defs {
                nested_structs.push(double_nest);
            }

            struct_def = format!("{}  pub {}: {}<'a>,\n", struct_def, field.name, nested_name)
        } else {
            struct_def = format!("{}  pub {}: {},\n", struct_def, field.name, type_name)
        }
    }

    if struct_def.contains("&'a") {
        needs_lifetime = true;
    }

    struct_def = format!(
        "pub struct {}{} {{\n{}}}\n",
        name.to_pascal_case(),
        if needs_lifetime { "<'a>" } else { "" },
        struct_def
    );
    (struct_def, nested_structs)
}

pub fn generate_action_bindings(
    action_config: ActionConfig,
    model_map: &BTreeMap<String, ModelConfig>,
    content_map: &BTreeMap<String, ContentDefinition>,
    auth_config: &Option<AuthConfig>,
) -> String {
    let mut defined_models = BTreeSet::new();
    let mut block_defs = vec![];

    let mut ffi_block = format!(
        r#"unsafe extern "C" {{
    fn host_get_input() -> i64;
    fn host_set_output(ptr: i32, len: i32) -> i32;
"#
    );

    let mut claims_struct_fill = String::new();

    if let Some(auth_config) = auth_config {
        let (top, nested) = fields_to_struct_lifetime(
            "claims".to_string(),
            auth_config.access_token.claims.clone(),
        );

        let mut block = top;

        for nest in nested {
            block = format!("{}\n{}", block, nest);
        }

        block_defs.push(block);

        claims_struct_fill = flex_to_struct_fill(
            false,
            "claims".to_string(),
            auth_config.access_token.claims.clone(),
        )
    }

    if action_config.protected.is_some() {
        let (accepts_type_name, accepts_struct_def) = action_config.accepts.to_stringified_type("");

        let (accepts_input_name, accepts_accessor) =
            if let Some((struct_name, struct_fields)) = accepts_struct_def {
                let (top, nested) = fields_to_struct(struct_name.clone(), struct_fields.clone());

                block_defs.push(top);

                for nest in nested {
                    block_defs.push(nest);
                }

                let fill = flex_to_struct_fill(true, struct_name.clone(), struct_fields);

                (struct_name, fill)
            } else {
                (
                    accepts_type_name,
                    format!(
                        "args{}.into()",
                        action_config.accepts.to_flexbuffer_accessor().unwrap()
                    ),
                )
            };

        let block = format!(
            r#"pub fn recv_in() -> Result<({}, Claims), Box<dyn Error>> {{
    let input = unsafe {{ host_get_input() }};

    let input_ptr = (input >> 32) as i32;
    let input_len = input as i32;

    let input = unsafe {{
        Vec::from_raw_parts(input_ptr as *mut u8, input_len as usize, input_len as usize)
    }};

    let root = flexbuffers::Reader::get_root(&input[..])?;

    let args = root.as_vector().idx(0);
    let claims = root.as_vector().idx(1);

    Ok(({}, {}))
}}"#,
            accepts_input_name, accepts_accessor, claims_struct_fill
        );

        block_defs.push(block);
    } else {
        let (accepts_type_name, accepts_struct_def) = action_config.accepts.to_stringified_type("");

        let (accepts_input_name, accepts_accessor) =
            if let Some((struct_name, struct_fields)) = accepts_struct_def {
                let (top, nested) = fields_to_struct(struct_name.clone(), struct_fields.clone());

                block_defs.push(top);

                for nest in nested {
                    block_defs.push(nest);
                }

                let fill = flex_to_struct_fill(true, struct_name.clone(), struct_fields);

                (struct_name, fill)
            } else {
                (
                    accepts_type_name,
                    format!(
                        "args{}.into()",
                        action_config.accepts.to_flexbuffer_accessor().unwrap()
                    ),
                )
            };

        let block = format!(
            r#"pub fn recv_in() -> Result<{}, Box<dyn Error>> {{
        let input = unsafe {{ host_get_input() }};
    
        let input_ptr = (input >> 32) as i32;
        let input_len = input as i32;
    
        let input = unsafe {{
            Vec::from_raw_parts(input_ptr as *mut u8, input_len as usize, input_len as usize)
        }};
    
        let root = flexbuffers::Reader::get_root(&input[..])?;
    
        let args = root.as_vector().idx(0);
    
        Ok({})
    }}"#,
            accepts_input_name, accepts_accessor
        );

        block_defs.push(block);
    }

    let (returns_type_name, returns_struct_def) = action_config
        .returns
        .to_stringified_type_w_lifetime("", "a");

    let (returns_name, returns_builder) =
        if let Some((struct_name, struct_fields)) = returns_struct_def {
            (struct_name, "")
        } else {
            if let Kind::Uuid = action_config.returns {
                (returns_type_name, "builder.build_singleton(&output[..]);")
            } else {
                (returns_type_name, "builder.build_singleton(output);")
            }
        };

    let block = format!(
        r#"pub fn send_out<'a>(output: {}) -> Result<(), Box<dyn Error>> {{
    let mut builder = flexbuffers::Builder::default();

    {}

    let mut output = builder.view().to_vec();


    let output_len = output.len();
    let output_ptr = output.as_mut_ptr();

    std::mem::forget(output);
    let res = unsafe {{ host_set_output(output_ptr as i32, output_len as i32) }};

    if res == 1 {{
        Ok(())
    }} else {{
        Err("failed to write to output".into())
    }}
}}"#,
        returns_name, returns_builder
    );

    block_defs.push(block);

    for trigger in action_config.triggered_by {
        match trigger {
            ActionTrigger::Registration => {
                // validate the input is of single
                // type string (for username).
            }
            ActionTrigger::Login => {}
            ActionTrigger::Job { expression } => {
                // validated that input type is Void
            }
            ActionTrigger::Ordinary => {
                //
            }
            ActionTrigger::Form {
                route,
                method,
                redirect,
            } => {
                //
            }
            ActionTrigger::Rest { route, method } => {
                //
            }
            ActionTrigger::Grpc => {}

            ActionTrigger::Content { name } => {
                //
            }
            ActionTrigger::Model { name, op } => {
                // validate the input type is object
                // and that its fields overlap and can
                // be mapped to from the source model.
            }
        }
    }

    let mut auth_has_been_def = false;

    for access in action_config.access {
        match access {
            ActionAccessPermission::Auth { ops } => {
                for op in ops {
                    match op {
                        ActionAccessAuthOps::SetTokenFields => {
                            ffi_block = format!(
                                "{}\nfn host_auth_set_token_claims(ptr: i32, len: i32) -> i32;",
                                ffi_block
                            );

                            if let Some(auth_config) = auth_config {
                                if !auth_has_been_def {
                                    auth_has_been_def = true;

                                    let block = format!(
                                        r#"
    pub fn set_token_claims(username: &str, claims: Claims) -> Result<(), Box<dyn Error>> {{
        let mut builder = flexbuffers::Builder::default();
        let mut req = builder.start_vector();
    
        req.push(username);
    
        {}
    
        req.end_vector();
    
        let mut req = builder.view().to_vec();
    
        let len = req.len();
        let ptr = req.as_mut_ptr();
    
        std::mem::forget(req);
    
        unsafe {{ host_auth_set_token_claims(ptr as i32, len as i32) }};
    
        Ok(())
    }}
    "#,
                                        struct_to_vec_push(
                                            "req".into(),
                                            "claims".into(),
                                            auth_config.access_token.claims.clone()
                                        )
                                    );

                                    block_defs.push(block);
                                }
                            }
                        }
                    }
                }
            }
            ActionAccessPermission::Model { name, ops } => {
                for op in ops {
                    match op {
                        ActionAccessModelOps::Insert => {
                            //
                            ffi_block = format!(
                                "{}\nfn host_storage_insert(ptr: i32, len: i32) -> i64;
    fn host_storage_insert_child(ptr: i32, len: i32) -> i64;",
                                ffi_block
                            );

                            if let Some(model_config) = model_map.get(&name) {
                                let mut block = String::new();

                                if !defined_models.contains(&model_config.name) {
                                    let (top, nested) = fields_to_struct_lifetime(
                                        model_config.name.clone(),
                                        model_config.fields.clone(),
                                    );

                                    defined_models.insert(model_config.name.clone());

                                    block = top;

                                    for nest in nested {
                                        block = format!("{}\n{}", block, nest);
                                    }
                                }

                                block = format!(
                                    r#"{}
pub fn insert_{}({}: {}) -> Result<[u8; 16], Box<dyn Error>> {{
    let mut builder = flexbuffers::Builder::default();
    let mut req = builder.start_vector();

    req.push({});
    
    {}
    
    req.end_vector();

    let mut req = builder.view().to_vec();

    let len = req.len();
    let ptr = req.as_mut_ptr();

    std::mem::forget(req);

    let uuid = unsafe {{ host_storage_insert(ptr as i32, len as i32) }};

    let uuid_ptr = (uuid >> 32) as i32;
    let uuid_len = uuid as i32;

    let uuid =
        unsafe {{ Vec::from_raw_parts(uuid_ptr as *mut u8, uuid_len as usize, uuid_len as usize) }};

    let mut out = [0u8; 16];
    out[0..16].copy_from_slice(&uuid[..]);

    Ok(out)
}}"#,
                                    block,
                                    model_config.name,
                                    model_config.name,
                                    model_config.name.to_pascal_case(),
                                    model_config.idx,
                                    struct_to_vec_push(
                                        "req".into(),
                                        model_config.name.clone(),
                                        model_config.fields.clone()
                                    )
                                );

                                /* // todo: add child inserts for Owns links
                                pub fn storage_insert_child(
                                    parent_idx: u8,
                                    parent_uuid: &[u8],
                                    child_idx: u8,
                                    payload: &[u8],
                                ) -> Result<[u8; 16], Box<dyn Error>> {
                                    let mut builder = flexbuffers::Builder::default();
                                    let mut req = builder.start_vector();

                                    req.push(parent_idx);
                                    req.push(parent_uuid);
                                    req.push(child_idx);
                                    req.push(payload);
                                    req.end_vector();

                                    let mut req = builder.view().to_vec();

                                    let len = req.len();
                                    let ptr = req.as_mut_ptr();

                                    std::mem::forget(req);

                                    let uuid = unsafe { host_storage_insert_child(ptr as i32, len as i32) };

                                    let uuid_ptr = (uuid >> 32) as i32;
                                    let uuid_len = uuid as i32;

                                    let uuid =
                                        unsafe { Vec::from_raw_parts(uuid_ptr as *mut u8, uuid_len as usize, uuid_len as usize) };

                                    let mut out = [0u8; 16];
                                    out[0..16].copy_from_slice(&uuid[..]);

                                    Ok(out)
                                }
                                */

                                block_defs.push(block);
                            }

                            // create the model struct
                            // create the function definition
                            // push to block defs
                        }
                        ActionAccessModelOps::Query => {}
                        ActionAccessModelOps::Search => {}
                        ActionAccessModelOps::Update => {}
                        ActionAccessModelOps::Get => {}
                        ActionAccessModelOps::Delete => {}
                    }
                }
            }
            ActionAccessPermission::Content { name } => {
                //
            }
            ActionAccessPermission::Integration { name } => {}
            ActionAccessPermission::Action { name } => {}
        }
    }

    // action_config.returns

    ffi_block = format!("{}\n}}", ffi_block);

    let mut generated_file = format!("{}\n{}", ffi_block, BINDINGS);

    for block_def in block_defs {
        generated_file = format!("{}{}", generated_file, block_def);
    }

    generated_file
}
