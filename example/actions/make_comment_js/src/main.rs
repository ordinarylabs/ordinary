use ordinary::{
    Comment, SendPost, get_post_object, insert_comment, placeholder_post, recv_in, send_out,
};

use rquickjs::{Context, Ctx, Function, Result, Runtime, Value};

const JS: &'static str = concat!(
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/index.js")),
    "main(globalThis.__params, globalThis.__claims)"
);

fn print(lvl: u8, s: String) {
    ordinary::trace(lvl, &s).unwrap();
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
  debug(...v) {
    globalThis.__print(0, `${v.join(" ")}`);
  },
  log(...v) {
    globalThis.__print(1, `${v.join(" ")}`);
  },
  info(...v) {
    globalThis.__print(1, `${v.join(" ")}`);
  },
  warn(...v) {
    globalThis.__print(2, `${v.join(" ")}`);
  },
  error(...v) {
    globalThis.__print(3, `${v.join(" ")}`);
  },
}
"#,
        )?;

        global.set(
            "__getPostObject",
            Function::new(
                ctx.clone(),
                |ctx: Ctx, field: Value, val: Value| -> Result<()> {
                    // todo: switch to rquickjs_serde when https://github.com/rquickjs/rquickjs-serde/issues/1 is resolved

                    let field = field.as_number().expect("field not passed as number") as u8;

                    // ?? temp start
                    let stringified = val
                        .try_into_string()
                        .expect("is not stringified.")
                        .to_string()
                        .expect("is not string.");

                    let value: Vec<u8> =
                        serde_json::from_str(&stringified).expect("failed to deserialize comment.");
                    // ?? temp end

                    if let Ok(post) = get_post_object(field, &value) {
                        let global = ctx.globals();

                        if let Ok(post) = rquickjs_serde::to_value(ctx.clone(), post) {
                            global.set("__getPostObjectResult", post)?;
                        }
                    }

                    Ok(())
                },
            )?
            .with_name("__getPostObject"),
        )?;

        global.set(
            "__insertComment",
            Function::new(ctx.clone(), |ctx: Ctx, val: Value| -> Result<()> {
                // todo start: switch back to rquickjs_serde when https://github.com/rquickjs/rquickjs-serde/issues/1 is resolved
                // let mut d = rquickjs_serde::Deserializer::from(val);
                // let comment = Comment::deserialize(&mut d).expect("failed to deserialize comment");
                // todo end

                // ?? temp start
                let stringified = val
                    .try_into_string()
                    .expect("is not stringified.")
                    .to_string()
                    .expect("is not string.");

                let comment: Comment =
                    serde_json::from_str(&stringified).expect("failed to deserialize comment.");
                // ?? temp end

                if let Ok(uuid) = insert_comment(comment) {
                    let global = ctx.globals();
                    global.set("__insertCommentResult", uuid.to_vec())?;
                }

                Ok(())
            })?
            .with_name("__insertComment"),
        )?;

        ctx.eval::<(), _>(
            r#"
globalThis.Ordinary = {
  getPostObject(field, value) {
    globalThis.__getPostObject(field, JSON.stringify(value));
    return globalThis.__getPostObjectResult;
  },
  insertComment(comment) {
    // todo: remove stringify when https://github.com/rquickjs/rquickjs-serde/issues/1 is resolved
    globalThis.__insertComment(JSON.stringify(comment));
    return globalThis.__insertCommentResult;
  },
}
"#,
        )?;

        if let Ok((params, claims)) = recv_in() {
            if let Ok(params) = rquickjs_serde::to_value(ctx.clone(), params) {
                global.set("__params", params)?;
            }
            if let Ok(claims) = rquickjs_serde::to_value(ctx.clone(), claims) {
                global.set("__claims", claims)?;
            }
        }

        if let Ok(ret) = ctx.eval::<Value<'_>, _>(JS) {
            if let Ok(out) = rquickjs_serde::from_value::<[u8; 16]>(ret) {
                if let Err(err) = send_out(out) {
                    ordinary::trace(3, &err.to_string()).unwrap();
                }
            }
        }

        Ok(())
    })?;

    Ok(())
}
