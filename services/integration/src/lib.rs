use bytes::Bytes;
use configinator::{IntegrationConfig, IntegrationProtocol};
use notatype::json_to_flexbuffer_vec;
use prost::Message;

#[derive(Clone)]
pub struct Integration {
    pub config: IntegrationConfig,
}

impl Integration {
    pub fn new(config: IntegrationConfig) -> Result<Integration, Box<dyn std::error::Error>> {
        Ok(Integration { config })
    }

    /// accepts and returns as JSON string
    pub async fn json(&self, payload: String) -> Result<String, Box<dyn std::error::Error>> {
        match &self.config.protocol {
            IntegrationProtocol::Rest { method, headers } => {
                let res = self.rest(method, headers, payload).await?;

                // translate any mappings

                Ok(res.to_string())
            }
            IntegrationProtocol::Grpc { metadata } => Ok("".into()),
            IntegrationProtocol::CapnProto => Ok("".into()),
            IntegrationProtocol::GraphQL => Ok("".into()),
            IntegrationProtocol::Postgres { statement } => Ok("".into()),
            IntegrationProtocol::OpenSearch => Ok("".into()),
            IntegrationProtocol::Smtp => Ok("".into()),
        }
    }

    // accepts and returns as FlexBuffer bytes.
    pub async fn flexbuffer(&self, payload: &Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        match &self.config.protocol {
            IntegrationProtocol::Rest { method, headers } => {
                // translate flexbuffer to json

                let json = String::new();
                let res = self.rest(method, headers, json).await.unwrap();

                let mut builder = flexbuffers::Builder::default();

                let mut vec = builder.start_vector();
                json_to_flexbuffer_vec(&self.config.recv, &res, &mut vec)?;
                vec.end_vector();

                Ok(Bytes::copy_from_slice(builder.view()))
            }
            IntegrationProtocol::Grpc { metadata } => Ok(Bytes::new()),
            IntegrationProtocol::CapnProto => Ok(Bytes::new()),
            IntegrationProtocol::GraphQL => Ok(Bytes::new()),
            IntegrationProtocol::Postgres { statement } => Ok(Bytes::new()),
            IntegrationProtocol::OpenSearch => Ok(Bytes::new()),
            IntegrationProtocol::Smtp => Ok(Bytes::new()),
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
