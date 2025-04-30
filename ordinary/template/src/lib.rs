use bytes::Bytes;
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::sync::Arc;
use stewball::Storage;

#[derive(Deserialize, Serialize, Clone)]
pub enum TemplateCache {
    Never,
    Static,
    Computed,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct TemplateConfig {
    pub name: String,
    pub path: String,
    pub route: String,
    pub cache: Option<TemplateCache>,
}

#[derive(Clone)]
pub struct Template {
    pub config: TemplateConfig,

    storage: Arc<Storage>,
    extension_tx: flume::Sender<(u8, Bytes, oneshot::Sender<Bytes>)>,
    integration_tx: flume::Sender<(u8, Bytes, oneshot::Sender<Bytes>)>,
}

impl Template {
    pub fn new(
        config: TemplateConfig,
        storage: Arc<Storage>,
        extension_tx: flume::Sender<(u8, Bytes, oneshot::Sender<Bytes>)>,
        integration_tx: flume::Sender<(u8, Bytes, oneshot::Sender<Bytes>)>,
    ) -> Result<Template, Box<dyn Error>> {
        Ok(Template {
            config,
            storage,
            extension_tx,
            integration_tx,
        })
    }

    // accepts token + path + params and then uses config to go request all the stuff
    pub async fn query(&self, payload: Bytes) -> Result<Bytes, Box<dyn Error>> {
        // get all the async services stuff
        // produces the data as flexbuffer
        Ok(Bytes::new())
    }

    pub async fn render(
        &self,
        path: String,
        token: Option<String>,
        params: Option<String>,
    ) -> Result<Bytes, Box<dyn Error>> {
        println!("hiya {path}");
        // translate into query payload

        let result = self.query(Bytes::new()).await?;

        // cram the resulting flexbuffer into the renderer

        Ok(result)
    }
}
