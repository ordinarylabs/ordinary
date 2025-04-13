use std::error::Error;

#[derive(Clone)]
pub struct Template {
    pub name: String,
}

impl Template {
    pub fn new(name: String) -> Template {
        Template { name }
    }

    pub fn process(&self, args: Vec<u8>) -> Result<Vec<u8>, Box<dyn Error>> {
        Ok(args)
    }
}
