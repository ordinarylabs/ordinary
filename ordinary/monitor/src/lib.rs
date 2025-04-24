// ?? events get stored in a dedicated lmdb database
// ?? and a request ID is created upon entry, with details
// ?? about the event, and then that request ID is used
// ?? to read/write on the recorded event. we can worry
// ?? about event storage optimization later.

use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
pub struct MonitorConfig {}

pub struct Monitor {
    config: MonitorConfig,
}

impl Monitor {
    pub fn new(config: MonitorConfig) -> Result<Monitor, Box<dyn std::error::Error>> {
        Ok(Monitor { config })
    }
}
