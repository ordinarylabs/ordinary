use ordinary::{get_post_objects, recv_in, search_post_object, send_out};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let search = recv_in()?;

    // let posts = search_post_object(2, search.as_bytes())?;
    let posts = get_post_objects()?;

    let stringified = serde_json::to_string(&posts)?;
    ordinary::trace(1, &stringified)?;

    send_out(&stringified)
}
