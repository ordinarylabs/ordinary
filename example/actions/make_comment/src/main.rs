use ordinary::{insert_comment, recv_in, send_out, Claims, Comment, Params};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let (Params { uuid, body }, Claims { user, role }) = recv_in()?;

    // let uuid = insert_comment(Comment {
    //     reference: uuid,
    //     body: &body,
    // })?;

    send_out(uuid)
}
