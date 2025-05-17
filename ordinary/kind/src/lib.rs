use bytes::Bytes;
use flexbuffers::{MapBuilder, VectorBuilder};
use heck::ToPascalCase;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub enum ActionOp {
    Set(u8, Bytes),
    Call(u8, Bytes),
}

pub enum ActionRes {
    Set,
    Call(Bytes),
}

#[derive(Deserialize, Serialize, Clone)]
pub struct ContentField {
    pub name: String,
    pub value: Value,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct ContentObject {
    pub name: String,
    pub fields: Vec<ContentField>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Field {
    pub idx: u8,
    pub name: String,
    pub kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub mapping: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub indexed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub unique: Option<bool>,
}

#[derive(Serialize, Deserialize, Clone)]
pub enum Kind {
    Void,
    Bool,
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
    F32,
    F64,
    Uuid,
    Blob,
    String,
    List { kind: Box<Kind> },
    // Enum { name: String, opts: Vec<String> },
    Object { name: String, fields: Vec<Field> },
}

impl Kind {
    pub fn to_stringified_type(&self, prefix: &str) -> (String, Option<(String, Vec<Field>)>) {
        match self {
            Self::Void => ("()".to_string(), None),
            Self::Bool => ("bool".to_string(), None),
            Self::I8 => ("i8".to_string(), None),
            Self::U8 => ("u8".to_string(), None),
            Self::I16 => ("i16".to_string(), None),
            Self::U16 => ("u16".to_string(), None),
            Self::I32 => ("i32".to_string(), None),
            Self::U32 => ("u32".to_string(), None),
            Self::I64 => ("i64".to_string(), None),
            Self::U64 => ("u64".to_string(), None),
            Self::F32 => ("f32".to_string(), None),
            Self::F64 => ("f64".to_string(), None),
            Self::Uuid => ("[u8; 16]".to_string(), None),
            Self::Blob => ("Vec<u8>".to_string(), None),
            Self::String => ("String".to_string(), None),
            Self::List { kind } => {
                let (kind, fields) = kind.to_stringified_type(prefix);
                (format!("Vec<{}>", kind), fields)
            }
            // Self::Enum { name, opts } => {
            //     let enum_name = format!("{}{}", prefix, name.to_pascal_case());

            // }
            Self::Object { name, fields } => {
                let struct_name = format!("{}{}", prefix, name.to_pascal_case());
                (struct_name.clone(), Some((struct_name, fields.clone())))
            }
        }
    }
}

pub fn json_to_flexbuffer_vec(
    kind: &Kind,
    value: &serde_json::Value,
    vec: &mut VectorBuilder<'_>,
) -> Result<(), Box<dyn std::error::Error>> {
    match &value {
        serde_json::Value::Null => {
            if let Kind::Void = kind {
                vec.push(())
            } else {
                return Err("should not be null".into());
            }
        }
        serde_json::Value::Bool(v) => {
            if let Kind::Bool = kind {
                vec.push(*v);
            } else {
                return Err("got back invalid type for...".into());
            }
        }
        serde_json::Value::Number(v) => match kind {
            Kind::I8 => {
                if let Some(number) = v.as_i64() {
                    if number <= i8::MAX.into() && number >= i8::MIN.into() {
                        vec.push(number as i8);
                    }
                } else {
                    return Err("not a i8".into());
                }
            }
            Kind::U8 => {
                if let Some(number) = v.as_u64() {
                    if number <= u8::MAX.into() {
                        vec.push(number as u8);
                    }
                } else {
                    return Err("not a u8".into());
                }
            }
            Kind::I16 => {
                if let Some(number) = v.as_i64() {
                    if number <= i16::MAX.into() && number >= i16::MIN.into() {
                        vec.push(number as i16);
                    }
                } else {
                    return Err("not a i16".into());
                }
            }
            Kind::U16 => {
                if let Some(number) = v.as_u64() {
                    if number <= u16::MAX.into() {
                        vec.push(number as u16);
                    }
                } else {
                    return Err("not a u16".into());
                }
            }
            Kind::I32 => {
                if let Some(number) = v.as_i64() {
                    if number <= i32::MAX.into() && number >= i32::MIN.into() {
                        vec.push(number as i32);
                    }
                } else {
                    return Err("not a i32".into());
                }
            }
            Kind::U32 => {
                if let Some(number) = v.as_u64() {
                    if number <= u32::MAX.into() {
                        vec.push(number as u32);
                    }
                } else {
                    return Err("not a u32".into());
                }
            }
            Kind::I64 => {
                if let Some(number) = v.as_i64() {
                    vec.push(number);
                } else {
                    return Err("not a i64".into());
                }
            }
            Kind::U64 => {
                if let Some(number) = v.as_u64() {
                    vec.push(number);
                } else {
                    return Err("not a u64".into());
                }
            }
            Kind::F32 => {
                if let Some(number) = v.as_f64() {
                    if number <= f32::MAX.into() && number >= f32::MIN.into() {
                        vec.push(number as f32);
                    }
                } else {
                    return Err("not a f32".into());
                }
            }
            Kind::F64 => {
                if let Some(number) = v.as_f64() {
                    vec.push(number);
                } else {
                    return Err("not a f64".into());
                }
            }
            _ => return Err("not supposed to be a number".into()),
        },
        serde_json::Value::String(v) => match kind {
            Kind::String => {
                vec.push(v.as_str());
            }
            Kind::Uuid => {}
            _ => return Err("not string type".into()),
        },
        serde_json::Value::Array(v) => match kind {
            Kind::List { kind } => {
                let mut vec = vec.start_vector();

                for value in v {
                    json_to_flexbuffer_vec(kind, value, &mut vec)?;
                }

                vec.end_vector();
            }
            Kind::Blob => {}
            Kind::Uuid => {}
            _ => return Err("not array type".into()),
        },
        serde_json::Value::Object(v) => {
            if let Kind::Object { name: _, fields } = &kind {
                // todo: don't use maps, just use indexes on fields
                let mut map = vec.start_map();

                for field in fields {
                    let name = match &field.mapping {
                        Some(mapping) => mapping,
                        None => &field.name,
                    };

                    json_to_flexbuffer_map(field, &v[&field.name], &mut map, name)?;
                }

                map.end_map();
            }
        }
    }

    Ok(())
}

// todo: don't use maps, just use indexes on fields to push to a vec
pub fn json_to_flexbuffer_map(
    field: &Field,
    value: &serde_json::Value,
    map: &mut MapBuilder<'_>,
    name: &String,
) -> Result<(), Box<dyn std::error::Error>> {
    match &value {
        serde_json::Value::Null => {
            if let Kind::Void = field.kind {
                map.push(name, ());
            } else {
                return Err("should not be null".into());
            }
        }
        serde_json::Value::Bool(v) => {
            if let Kind::Bool = field.kind {
                map.push(name, *v);
            } else {
                return Err("got back invalid type for...".into());
            }
        }
        serde_json::Value::Number(v) => match field.kind {
            Kind::I8 => {
                if let Some(number) = v.as_i64() {
                    if number <= i8::MAX.into() && number >= i8::MIN.into() {
                        map.push(name, number as i8);
                    }
                } else {
                    return Err("not a i8".into());
                }
            }
            Kind::U8 => {
                if let Some(number) = v.as_u64() {
                    if number <= u8::MAX.into() {
                        map.push(name, number as u8);
                    }
                } else {
                    return Err("not a u8".into());
                }
            }
            Kind::I16 => {
                if let Some(number) = v.as_i64() {
                    if number <= i16::MAX.into() && number >= i16::MIN.into() {
                        map.push(name, number as i16);
                    }
                } else {
                    return Err("not a i16".into());
                }
            }
            Kind::U16 => {
                if let Some(number) = v.as_u64() {
                    if number <= u16::MAX.into() {
                        map.push(name, number as u16);
                    }
                } else {
                    return Err("not a u16".into());
                }
            }
            Kind::I32 => {
                if let Some(number) = v.as_i64() {
                    if number <= i32::MAX.into() && number >= i32::MIN.into() {
                        map.push(name, number as i32);
                    }
                } else {
                    return Err("not a i32".into());
                }
            }
            Kind::U32 => {
                if let Some(number) = v.as_u64() {
                    if number <= u32::MAX.into() {
                        map.push(name, number as u32);
                    }
                } else {
                    return Err("not a u32".into());
                }
            }
            Kind::I64 => {
                if let Some(number) = v.as_i64() {
                    map.push(name, number);
                } else {
                    return Err("not a i64".into());
                }
            }
            Kind::U64 => {
                if let Some(number) = v.as_u64() {
                    map.push(name, number);
                } else {
                    return Err("not a u64".into());
                }
            }
            Kind::F32 => {
                if let Some(number) = v.as_f64() {
                    if number <= f32::MAX.into() && number >= f32::MIN.into() {
                        map.push(name, number as f32);
                    }
                } else {
                    return Err("not a f32".into());
                }
            }
            Kind::F64 => {
                if let Some(number) = v.as_f64() {
                    map.push(name, number);
                } else {
                    return Err("not a f64".into());
                }
            }
            _ => return Err("not supposed to be a number".into()),
        },
        serde_json::Value::String(v) => match field.kind {
            Kind::String => {
                map.push(name, v.as_str());
            }
            Kind::Uuid => {}
            _ => return Err("not string type".into()),
        },
        serde_json::Value::Array(v) => match &field.kind {
            Kind::List { kind } => {
                let mut vec = map.start_vector(name);

                for value in v {
                    json_to_flexbuffer_vec(&kind, value, &mut vec)?;
                }

                vec.end_vector();
            }
            Kind::Blob => {}
            Kind::Uuid => {}
            _ => return Err("not array type".into()),
        },
        serde_json::Value::Object(v) => {
            if let Kind::Object { name: _, fields } = &field.kind {
                let mut map = map.start_map(name);

                for field in fields {
                    let name = match &field.mapping {
                        Some(mapping) => mapping,
                        None => &field.name,
                    };

                    json_to_flexbuffer_map(field, &v[&field.name], &mut map, name)?;
                }

                map.end_map();
            }
        }
    }

    Ok(())
}
