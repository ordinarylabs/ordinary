use ordinary::{Claims, User, insert_user_model, recv_in, send_out, set_token_claims};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let username = recv_in()?;

    let uuid = insert_user_model(User {
        username: &username,
        comments: vec![],
        conversations: vec![],
        messages: vec![], // todo: should not generate field if one-to-many
        display_name: &username,
        pronouns: "",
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
