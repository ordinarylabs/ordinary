use ordinary::{insert_comment, recv_in, send_out, Comment, Params};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let Params { uuid, body } = recv_in()?;

    println!("from inside: {}", body);

    // let uuid = insert_comment(Comment {
    //     reference: uuid,
    //     body: &body,
    // })?;

    send_out(uuid)
}
