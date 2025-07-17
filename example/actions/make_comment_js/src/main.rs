use ordinary::{
    Claims, Comment, Params, SendPost, get_post_object, insert_comment, placeholder_post, recv_in,
    send_out,
};

use rquickjs::{Array, ArrayBuffer, Context, Ctx, Function, Result, Runtime, Value};
use serde::Serializer;

const JS: &'static str = concat!(
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/index.js")),
    "main(globalThis.params, globalThis.claims)"
);

fn print(s: String) {
    println!("{s}");
}

fn main() -> Result<()> {
    let rt = Runtime::new()?;
    let ctx = Context::full(&rt)?;

    ctx.with(|ctx| -> Result<()> {
        let global = ctx.globals();

        global.set(
            "__print",
            Function::new(ctx.clone(), print)?.with_name("__print")?,
        )?;
        ctx.eval::<(), _>(
            r#"
globalThis.console = {
  log(...v) {
    globalThis.__print(`${v.join(" ")}`);
  }
}
"#,
        )?;

        global.set(
            "__insertComment",
            Function::new(ctx.clone(), |ctx: Ctx, val: Value| -> Result<()> {
                let mut d = rquickjs_serde::Deserializer::from(val);
                let comment: Comment = serde::Deserialize::deserialize(&mut d)
                    .expect("failed to deserialize comment.");

                if let Ok(uuid) = insert_comment(comment) {
                    let mut s = rquickjs_serde::Serializer::from_context(ctx.clone())
                        .expect("failed to create serializer.");
                    s.serialize_bytes(&uuid[..])
                        .expect("failed to serialize bytes.");

                    let global = ctx.globals();

                    global.set("__insertCommentResult", s.value)?;
                }

                Ok(())
            })?
            .with_name("__insertComment"),
        )?;

        ctx.eval::<(), _>(
            r#"
globalThis.ordinary = {
  insertComment(comment) {
    globalThis.__insertComment(comment);
    return globalThis.__insertCommentResult;
  }
}
"#,
        )?;

        if let Ok((params, claims)) = recv_in() {
            if let Ok(params) = rquickjs_serde::to_value(ctx.clone(), params) {
                global.set("params", params)?;
            }
            if let Ok(claims) = rquickjs_serde::to_value(ctx.clone(), claims) {
                global.set("claims", claims)?;
            }
        }

        if let Ok(ret) = ctx.eval::<Value<'_>, _>(JS) {
            if let Ok(out) = rquickjs_serde::from_value::<[u8; 16]>(ret) {
                if let Err(err) = send_out(out) {
                    println!("{err}");
                }
            }
        }

        Ok(())
    })?;

    Ok(())
}
