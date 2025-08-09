use ordinary::{recv_in, send_out, Webmention};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let Webmention { source, target } = recv_in()?;

    ordinary::trace(2, &source)?;
    ordinary::trace(2, &target)?;

    send_out(())
}
