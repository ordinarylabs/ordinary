use bytes::Bytes;
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::sync::Arc;
use stewball::Storage;

#[derive(Deserialize, Serialize, Clone)]
pub struct TemplateConfig {
    pub name: String,

    pub path: String,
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

    pub async fn query(&self, payload: Bytes) -> Result<Bytes, Box<dyn Error>> {
        // get all the async services stuff
        // produces the data as flexbuffer
        Ok(Bytes::new())
    }

    pub async fn render(&self, payload: Bytes) -> Result<Bytes, Box<dyn Error>> {
        // produces the data as text
        let result = self.query(payload).await?;

        Ok(result)
    }
}
