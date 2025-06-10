use ordinary::{Claims, Comment, Params, insert_comment, recv_in, send_out};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let (Params { uuid, body }, Claims { user, role }) = recv_in()?;

    println!("inside wasm start");

    println!("user uuid: {:?}", user);
    println!("user role: {}", role);

    println!("comment ref: {:?}", uuid);
    println!("comment body: {}", body);

    // let uuid = insert_comment(Comment {
    //     reference: uuid,
    //     body: &body,
    // })?;

    println!("inside wasm end");

    send_out(uuid)
}
