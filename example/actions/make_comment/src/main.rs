use ordinary::{insert_comment, recv_in, send_out, Claims, Comment, Params};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let (Params { post_uuid, body }, Claims { user, role: _ }) = recv_in()?;

    println!("{:?}", user);

    insert_comment(Comment {
        reference: post_uuid,
        body: &body,
        author: user,
    })?;

    send_out(post_uuid)
}
