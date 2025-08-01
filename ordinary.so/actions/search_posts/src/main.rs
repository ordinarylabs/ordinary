use ordinary::{recv_in, search_post_objects, send_out};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let search = recv_in()?;

    let posts = search_post_objects(2, search.as_bytes())?;

    let stringified = serde_json::to_string(&posts)?;

    send_out(&stringified) //
}
