use std::error::Error;

#[derive(Clone)]
pub struct Template {}

impl Template {
    pub fn process(&self, args: Vec<u8>) -> Result<Vec<u8>, Box<dyn Error>> {
        Ok(args)
    }
}
