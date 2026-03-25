use ordinary::{recv_in, send_out};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let _ = recv_in()?;

    let out = serde_json::Value::Array(vec![]).to_string();
    send_out(out.as_str())
}
