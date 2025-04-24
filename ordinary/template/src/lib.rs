use serde::{Deserialize, Serialize};
use std::error::Error;

#[derive(Deserialize, Serialize, Clone)]
pub struct TemplateConfig {
    pub name: String,

    path: String,
}

#[derive(Clone)]
pub struct Template {
    pub config: TemplateConfig,
}

impl Template {
    pub fn new(config: TemplateConfig) -> Template {
        Template { config }
    }

    pub fn process(&self, args: Vec<u8>) -> Result<Vec<u8>, Box<dyn Error>> {
        Ok(args)
    }
}
