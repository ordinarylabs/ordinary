use ordinary::{Comment, Params, insert_comment, recv_in, send_out};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let Params { uuid, body } = recv_in()?;

    let uuid = insert_comment(Comment {
        reference: uuid,
        body: &body,
    })?;

    send_out(uuid)
}
