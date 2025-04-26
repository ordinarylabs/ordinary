use bytes::Bytes;
use flexbuffers::{MapBuilder, VectorBuilder};
use prost::Message;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone)]
pub enum IntegrationKind {
    Rest {
        method: String,
        headers: Vec<(String, String)>,
    },
    Grpc {
        metadata: Vec<(String, String)>,
    },
    Postgres {
        statement: String,
    },
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Property {
    name: String,
    kind: PropertyKind,
    number: Option<u32>,
    mapping: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub enum PropertyKind {
    Bool,
    String,
    I32,
    U32,
    List { kind: Box<PropertyKind> },
    Object { props: Vec<Property> },
}

#[derive(Serialize, Deserialize, Clone)]
pub struct IntegrationConfig {
    pub idx: u8,
    pub name: String,
    pub kind: IntegrationKind,
    pub endpoint: String,
    pub send: PropertyKind,
    pub recv: PropertyKind,
}

pub struct Integration {
    pub config: IntegrationConfig,
}

fn json_to_flexbuffer_vec(
    kind: &PropertyKind,
    value: &serde_json::Value,
    vec: &mut VectorBuilder<'_>,
) -> Result<(), Box<dyn std::error::Error>> {
    match &value {
        serde_json::Value::Null => {
            // todo: handle
        }
        serde_json::Value::Bool(v) => {
            if let PropertyKind::Bool = kind {
                vec.push(*v);
            } else {
                return Err("got back invalid type for...".into());
            }
        }
        serde_json::Value::Number(v) => match kind {
            PropertyKind::I32 => {
                if let Some(number) = v.as_i64() {
                    if number <= i32::MAX.into() && number >= i32::MIN.into() {
                        vec.push(number as i32);
                    }
                } else {
                    return Err("not a i32".into());
                }
            }
            PropertyKind::U32 => {
                if let Some(number) = v.as_u64() {
                    if number <= u32::MAX.into() {
                        vec.push(number as u32);
                    }
                } else {
                    return Err("not a u32".into());
                }
            }
            _ => return Err("not a number".into()),
        },
        serde_json::Value::String(v) => {
            if let PropertyKind::String = kind {
                vec.push(v.as_str());
            } else {
                return Err("got back invalid type for...".into());
            }
        }
        serde_json::Value::Array(v) => {
            if let PropertyKind::List { kind } = &kind {
                let mut vec = vec.start_vector();

                for value in v {
                    json_to_flexbuffer_vec(kind, value, &mut vec)?;
                }

                vec.end_vector();
            }
        }
        serde_json::Value::Object(v) => {
            if let PropertyKind::Object { props } = &kind {
                let mut map = vec.start_map();

                for property in props {
                    let name = match &property.mapping {
                        Some(mapping) => mapping,
                        None => &property.name,
                    };

                    json_to_flexbuffer_map(property, &v[&property.name], &mut map, name)?;
                }

                map.end_map();
            }
        }
    }

    Ok(())
}

fn json_to_flexbuffer_map(
    property: &Property,
    value: &serde_json::Value,
    map: &mut MapBuilder<'_>,
    name: &String,
) -> Result<(), Box<dyn std::error::Error>> {
    match &value {
        serde_json::Value::Null => {
            // todo: handle
        }
        serde_json::Value::Bool(v) => {
            if let PropertyKind::Bool = property.kind {
                map.push(name, *v);
            } else {
                return Err("got back invalid type for...".into());
            }
        }
        serde_json::Value::Number(v) => match property.kind {
            PropertyKind::I32 => {
                if let Some(number) = v.as_i64() {
                    if number <= i32::MAX.into() && number >= i32::MIN.into() {
                        map.push(name, number as i32);
                    }
                } else {
                    return Err("not a i32".into());
                }
            }
            PropertyKind::U32 => {
                if let Some(number) = v.as_u64() {
                    if number <= u32::MAX.into() {
                        map.push(name, number as u32);
                    }
                } else {
                    return Err("not a u32".into());
                }
            }
            _ => return Err("not a number".into()),
        },
        serde_json::Value::String(v) => {
            if let PropertyKind::String = property.kind {
                map.push(name, v.as_str());
            } else {
                return Err("got back invalid type for...".into());
            }
        }
        serde_json::Value::Array(v) => {
            if let PropertyKind::List { kind } = &property.kind {
                let mut vec = map.start_vector(name);

                for value in v {
                    json_to_flexbuffer_vec(kind, value, &mut vec)?;
                }

                vec.end_vector();
            }
        }
        serde_json::Value::Object(v) => {
            if let PropertyKind::Object { props } = &property.kind {
                let mut map = map.start_map(name);

                for property in props {
                    let name = match &property.mapping {
                        Some(mapping) => mapping,
                        None => &property.name,
                    };

                    json_to_flexbuffer_map(property, &v[&property.name], &mut map, name)?;
                }

                map.end_map();
            }
        }
    }

    Ok(())
}

fn flexbuffer_to_json() -> Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

impl Integration {
    pub fn new(config: IntegrationConfig) -> Result<Integration, Box<dyn std::error::Error>> {
        Ok(Integration { config })
    }

    /// accepts and returns as JSON string
    pub async fn json(&self, payload: String) -> Result<String, Box<dyn std::error::Error>> {
        match &self.config.kind {
            IntegrationKind::Rest { method, headers } => {
                let res = self.rest(method, headers, payload).await?;

                // translate any mappings

                Ok(res.to_string())
            }
            IntegrationKind::Grpc { metadata } => Ok("".into()),
            IntegrationKind::Postgres { statement } => Ok("".into()),
        }
    }

    // accepts and returns as FlexBuffer bytes.
    pub async fn flexbuffer(&self, payload: &Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        match &self.config.kind {
            IntegrationKind::Rest { method, headers } => {
                // translate flexbuffer to json

                let json = String::new();
                let res = self.rest(method, headers, json).await.unwrap();

                let mut builder = flexbuffers::Builder::default();

                let mut vec = builder.start_vector();
                json_to_flexbuffer_vec(&self.config.recv, &res, &mut vec)?;
                vec.end_vector();

                Ok(Bytes::copy_from_slice(builder.view()))
            }
            IntegrationKind::Grpc { metadata } => Ok(Bytes::new()),
            IntegrationKind::Postgres { statement } => Ok(Bytes::new()),
        }
    }

    async fn rest(
        &self,
        method: &String,
        headers: &Vec<(String, String)>,
        body: String,
    ) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
        let client = reqwest::Client::new();

        match method.as_str() {
            "GET" => {
                let mut req = client.get(self.config.endpoint.clone());

                for (key, val) in headers {
                    req = req.header(key, val);
                }

                let res: serde_json::Value = req.send().await?.json().await?;

                Ok(res)
            }
            "PUT" => {
                let mut req = client.put(self.config.endpoint.clone()).body(body);

                for (key, val) in headers {
                    req = req.header(key, val);
                }

                let res: serde_json::Value = req.send().await?.json().await?;

                Ok(res)
            }
            _ => return Err("invalid method".into()),
        }
    }

    async fn grpc(&self) -> Result<prost_types::Value, Box<dyn std::error::Error>> {
        // construct the RPC request

        let decoded = prost_types::Value::decode(&vec![][..])?;

        Ok(decoded)
    }

    async fn postgres(&self) -> Result<(), Box<dyn std::error::Error>> {
        Ok(())
    }
}
