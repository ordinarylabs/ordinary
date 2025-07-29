use ordinary::{
    get_post_object, insert_comment, placeholder_post, recv_in, send_out, Claims, Comment, Params,
    SendPost,
};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let (Params { post_uuid, body }, Claims { user, role: _ }) = recv_in()?;

    let res = placeholder_post(SendPost {
        title: "asdf",
        body: "asdfasdfasdfasdf",
        userId: 2,
    })?;

    ordinary::trace(1, &format!("inside: {:?}", res));

    if let Ok(post) = get_post_object(8, &post_uuid) {
        if post.uuid == post_uuid {
            let comment_uuid = insert_comment(Comment {
                reference: post_uuid,
                body: &body,
                author: user,
            })?;

            return send_out(comment_uuid);
        }
        Err(format!("no post uuid {:?} doesn't match {:?}", post_uuid, post.uuid).into())
    } else {
        Err(format!("no post with uuid {:?}", post_uuid).into())
    }
}
