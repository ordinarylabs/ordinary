use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub struct IntegrationConfig {
    name: String,
    domain: String,
}

pub struct Integration {}
