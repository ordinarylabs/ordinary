use ordinary::{Claims, User, insert_user, recv_in, send_out, set_token_claims};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let username = recv_in()?;

    let uuid = insert_user(User {
        username: &username,
        comments: vec![],
        conversations: vec![],
        messages: vec![], // todo: should not generate field if one-to-many
    })?;

    set_token_claims(
        &username,
        Claims {
            user: uuid,
            role: 1,
        },
    )?;

    send_out(())
}
