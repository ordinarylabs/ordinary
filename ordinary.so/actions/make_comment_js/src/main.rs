/// generated
const JS: &'static str = concat!(
    r#"globalThis.console = {
  debug(...v) { globalThis.__print(1, `${v.join(" ")}`); },
  log(...v) { globalThis.__print(2, `${v.join(" ")}`); },
  info(...v) { globalThis.__print(2, `${v.join(" ")}`); },
  warn(...v) { globalThis.__print(3, `${v.join(" ")}`); },
  error(...v) { globalThis.__print(4, `${v.join(" ")}`); },
};
globalThis.Ordinary = {
  placeholderPost(send) {
    // todo start: remove stringify when https://github.com/rquickjs/rquickjs-serde/issues/1 is resolved
    globalThis.__placeholderPost(JSON.stringify(send));
    return globalThis.__placeholderPostResult;
  },
  insertCommentModel(obj) {
    // todo: remove stringify when https://github.com/rquickjs/rquickjs-serde/issues/1 is resolved
    globalThis.__insertCommentModel(JSON.stringify(obj));
    return globalThis.__insertCommentModelResult;
  },
  queryCommentModel(fieldIdx, expression, value) {
    globalThis.__queryCommentModel(fieldIdx, expression, value);
    return globalThis.__queryCommentModelResult;
  },
  getPostContent(field, value) {
    globalThis.__getPostContent(field, value);
    return globalThis.__getPostContentResult;
  },
};"#,
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/index.js")),
    "action.main(globalThis.__params, globalThis.__claims)"
);

use rquickjs::{Context, Ctx, Function, Result, Runtime, Value};

fn print(lvl: u8, s: String) {
    ordinary::trace(lvl, &s).unwrap();
}

fn main() -> Result<()> {
    std::panic::set_hook(Box::new(|info| print(4, info.to_string())));

    let rt = Runtime::new()?;
    let ctx = Context::full(&rt)?;

    ctx.with(|ctx| -> Result<()> {
        let global = ctx.globals();

        global.set(
            "__print",
            Function::new(ctx.clone(), print)?.with_name("__print")?,
        )?;
                if let Ok((params, claims)) = ordinary::recv_in() {
                    if let Ok(params) = rquickjs_serde::to_value(ctx.clone(), params) {
                        global.set("__params", params)?;
                    }
                    if let Ok(claims) = rquickjs_serde::to_value(ctx.clone(), claims) {
                        global.set("__claims", claims)?;
                    }
                }
                
        global.set(
            "__placeholderPost",
            Function::new(
                ctx.clone(),
                |ctx: Ctx, send: String| -> Result<()> {
                    // todo start: switch to rquickjs_serde when https://github.com/rquickjs/rquickjs-serde/issues/1 is resolved
                    let send: ordinary::SendPost =
                        serde_json::from_str(send.as_str()).expect("failed to deserialize send");

                    if let Ok(recv) = ordinary::placeholder_post(send) {
                        let global = ctx.globals();

                        if let Ok(recv) = rquickjs_serde::to_value(ctx.clone(), recv) {
                            global.set("__placeholderPostResult", recv)?;
                        }
                    }

                    Ok(())
                },
            )?
            .with_name("__placeholderPost"),
        )?;
        global.set(
            "__insertCommentModel",
            Function::new(ctx.clone(), |ctx: Ctx, val: String| -> Result<()> {
                // todo start: switch to rquickjs_serde when https://github.com/rquickjs/rquickjs-serde/issues/1 is resolved
                let object: ordinary::WriteComment =
                    serde_json::from_str(val.as_str()).expect("failed to deserialize object");

                if let Ok(uuid) = ordinary::insert_comment_model(object) {
                    let global = ctx.globals();
                    global.set("__insertCommentModelResult", uuid.to_vec())?;
                }

                Ok(())
            })?
            .with_name("__insertCommentModel"),
        )?;
        global.set(
            "__queryCommentModel",
            Function::new(ctx.clone(), |ctx: Ctx, field_idx: u8, expression: u8, value: Vec<u8>| -> Result<()> {
                if let Ok(items) = ordinary::query_comment_model(field_idx, expression, &value) {
                    let global = ctx.globals();

                        if let Ok(items) = rquickjs_serde::to_value(ctx.clone(), items) {
                            global.set("__queryCommentModelResult", items)?;
                        }
                }

                Ok(())
            })?
            .with_name("__queryCommentModel"),
        )?;
        global.set(
            "__getPostContent",
            Function::new(
                ctx.clone(),
                |ctx: Ctx, field: u8, val: Vec<u8>| -> Result<()> {
                    if let Ok(obj) = ordinary::get_post_content(field, &val) {
                        let global = ctx.globals();

                        if let Ok(obj) = rquickjs_serde::to_value(ctx.clone(), obj) {
                            global.set("__getPostContentResult", obj)?;
                        }
                    }

                    Ok(())
                },
            )?
            .with_name("__getPostContent"),
        )?;
        match ctx.eval::<Value<'_>, _>(JS) {
            Ok(ret) => {
                match rquickjs_serde::from_value::<[u8; 16]>(ret) {
                    Ok(out) => {
                        if let Err(err) = ordinary::send_out(out) {
                            ordinary::trace(4, &err.to_string()).unwrap();
                        }
                    }
                    Err(err) => {
                        ordinary::trace(4, &err.to_string()).unwrap();
                    }
                }
            }
            Err(err) => {
                ordinary::trace(4, &err.to_string()).unwrap();
            } 
        }

        Ok(())
    })?;

    Ok(())
}