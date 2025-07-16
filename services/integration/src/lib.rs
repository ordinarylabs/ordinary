use bytes::Bytes;
use configinator::{IntegrationConfig, IntegrationProtocol};
use notatype::{flexbuffer_reader_to_json, json_to_flexbuffer_vec};
use prost::Message;

#[derive(Clone)]
pub struct Integration {
    pub config: IntegrationConfig,
}

impl Integration {
    pub fn new(config: IntegrationConfig) -> Result<Integration, Box<dyn std::error::Error>> {
        Ok(Integration { config })
    }

    pub fn exec(&self, payload: &[u8]) -> Result<Bytes, Box<dyn std::error::Error>> {
        match &self.config.protocol {
            IntegrationProtocol::Rest { method, headers } => {
                let root = flexbuffers::Reader::get_root(payload)?;
                let json = flexbuffer_reader_to_json(&self.config.send, root.as_vector().idx(0));

                let res = self.rest(method, headers, json.to_string())?;

                let mut builder =
                    flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
                let mut builder_vec = builder.start_vector();

                json_to_flexbuffer_vec(&self.config.recv, &res, &mut builder_vec)?;

                builder_vec.end_vector();

                Ok(Bytes::copy_from_slice(builder.view()))
            }
            IntegrationProtocol::Grpc { metadata: _ } => Ok(Bytes::new()),
            IntegrationProtocol::CapnProto => Ok(Bytes::new()),
            IntegrationProtocol::GraphQL => Ok(Bytes::new()),
            IntegrationProtocol::Postgres { statement: _ } => Ok(Bytes::new()),
            IntegrationProtocol::OpenSearch => Ok(Bytes::new()),
            IntegrationProtocol::Smtp => Ok(Bytes::new()),
        }
    }

    fn rest(
        &self,
        method: &String,
        headers: &Vec<(String, String)>,
        body: String,
    ) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
        let client = reqwest::blocking::Client::new();

        match method.as_str() {
            "GET" => {
                let mut req = client.get(self.config.endpoint.clone());

                for (key, val) in headers {
                    req = req.header(key, val);
                }

                let res: serde_json::Value = req.send()?.json()?;

                Ok(res)
            }
            "POST" => {
                let mut req = client.post(self.config.endpoint.clone()).body(body);

                for (key, val) in headers {
                    req = req.header(key, val);
                }

                let res: serde_json::Value = req.send()?.json()?;

                Ok(res)
            }
            "PUT" => {
                let mut req = client.put(self.config.endpoint.clone()).body(body);

                for (key, val) in headers {
                    req = req.header(key, val);
                }

                let res: serde_json::Value = req.send()?.json()?;

                Ok(res)
            }
            "PATCH" => {
                let mut req = client.patch(self.config.endpoint.clone()).body(body);

                for (key, val) in headers {
                    req = req.header(key, val);
                }

                let res: serde_json::Value = req.send()?.json()?;

                Ok(res)
            }
            "DELETE" => {
                let mut req = client.delete(self.config.endpoint.clone()).body(body);

                for (key, val) in headers {
                    req = req.header(key, val);
                }

                let res: serde_json::Value = req.send()?.json()?;

                Ok(res)
            }
            _ => return Err("invalid method".into()),
        }
    }

    async fn _grpc(&self) -> Result<prost_types::Value, Box<dyn std::error::Error>> {
        // construct the RPC request

        let decoded = prost_types::Value::decode(&vec![][..])?;

        Ok(decoded)
    }

    async fn _postgres(&self) -> Result<(), Box<dyn std::error::Error>> {
        Ok(())
    }
}
