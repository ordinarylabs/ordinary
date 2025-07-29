use ordinary::{Params, recv_in, send_out};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let Params { prev, next } = recv_in()?;

    // todo: diff them and trigger an integration that posts out
    // todo: to mastodon inboxes.

    send_out(())
}
