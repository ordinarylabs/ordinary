use ordinary::{recv_in, send_out, Params};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let Params { prev, next } = recv_in()?;

    // ?? post out any new webmentions

    send_out(())
}
