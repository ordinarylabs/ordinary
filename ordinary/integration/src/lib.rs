use bytes::Bytes;
use prost::Message;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub enum Kind {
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

#[derive(Serialize, Deserialize)]
pub enum IO {
    Bool {
        number: Option<u32>,
        name: Option<String>,
        mapping: Option<String>,
    },
    String {
        number: Option<u32>,
        name: Option<String>,
        mapping: Option<String>,
    },
    I32 {
        number: Option<u32>,
        name: Option<String>,
        mapping: Option<String>,
    },
    U32 {
        number: Option<u32>,
        name: Option<String>,
        mapping: Option<String>,
    },
    List {
        number: Option<u32>,
        name: Option<String>,
        mapping: Option<String>,
        kind: Box<IO>,
    },
    Map {
        number: Option<u32>,
        name: Option<String>,
        mapping: Option<String>,
        properties: Vec<IO>,
    },
}

#[derive(Serialize, Deserialize)]
pub struct IntegrationConfig {
    pub name: String,
    pub kind: Kind,
    pub endpoint: String,
    pub send: Vec<IO>,
    pub recv: Vec<IO>,
}

pub struct Integration {
    pub config: IntegrationConfig,
}

impl Integration {
    pub fn new(config: IntegrationConfig) -> Result<Integration, Box<dyn std::error::Error>> {
        Ok(Integration { config })
    }

    /// returns as JSON string
    pub async fn json(&self, payload: &Bytes) -> Result<String, Box<dyn std::error::Error>> {
        match &self.config.kind {
            Kind::Rest { method, headers } => {
                let res = self.rest(method, headers).await?;

                // translate any mappings

                Ok(res.to_string())
            }
            Kind::Grpc { metadata } => Ok("".into()),
            Kind::Postgres { statement } => Ok("".into()),
        }
    }

    // returns as FlexBuffer bytes.
    pub async fn flexbuffer(&self, payload: &Bytes) -> Result<Bytes, String> {
        match &self.config.kind {
            Kind::Rest { method, headers } => {
                let res = self.rest(method, headers).await.unwrap();

                // translate any mappings

                Ok(Bytes::new())
            }
            Kind::Grpc { metadata } => Ok(Bytes::new()),
            Kind::Postgres { statement } => Ok(Bytes::new()),
        }
    }

    async fn rest(
        &self,
        method: &String,
        headers: &Vec<(String, String)>,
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
            "PUT" => Ok("".into()),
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
