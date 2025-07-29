/// generated
const JS: &'static str = concat!(
    r#"globalThis.console = {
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
};
globalThis.Ordinary = {
                  setTokenClaims(username, claims) {
                    // todo start: remove stringify when https://github.com/rquickjs/rquickjs-serde/issues/1 is resolved
                    globalThis.__setTokenClaims(username, JSON.stringify(claims));
                  },
  insertUser(obj) {
    // todo: remove stringify when https://github.com/rquickjs/rquickjs-serde/issues/1 is resolved
    globalThis.__insertUser(JSON.stringify(obj));
    return globalThis.__insertUserResult;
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
    let rt = Runtime::new()?;
    let ctx = Context::full(&rt)?;

    ctx.with(|ctx| -> Result<()> {
        let global = ctx.globals();

        global.set(
            "__print",
            Function::new(ctx.clone(), print)?.with_name("__print")?,
        )?;
        if let Ok(params) = ordinary::recv_in() {
            if let Ok(params) = rquickjs_serde::to_value(ctx.clone(), params) {
                global.set("__params", params)?;
            }
        }
        
                        global.set(
                            "__setTokenClaims",
                            Function::new(
                                ctx.clone(),
                                |_ctx: Ctx, username: String, claims: String| -> Result<()> {
                                    // todo start: switch to rquickjs_serde when https://github.com/rquickjs/rquickjs-serde/issues/1 is resolved
                                    let claims: ordinary::Claims =
                                        serde_json::from_str(&claims).expect("failed to deserialize claims");
                
                                    ordinary::set_token_claims(&username, claims).expect("claims not set");
                
                                    Ok(())
                                },
                            )?
                            .with_name("__setTokenClaims"),
                        )?;
        global.set(
            "__insertUser",
            Function::new(ctx.clone(), |ctx: Ctx, val: String| -> Result<()> {
                // todo start: switch to rquickjs_serde when https://github.com/rquickjs/rquickjs-serde/issues/1 is resolved
                let object: ordinary::User =
                    serde_json::from_str(&val).expect("failed to deserialize object");

                if let Ok(uuid) = ordinary::insert_user(object) {
                    let global = ctx.globals();
                    global.set("__insertUserResult", uuid.to_vec())?;
                }

                Ok(())
            })?
            .with_name("__insertComment"),
        )?;
        if let Ok(ret) = ctx.eval::<Value<'_>, _>(JS) {
            if let Ok(out) = rquickjs_serde::from_value::<()>(ret) {
                if let Err(err) = ordinary::send_out(out) {
                    ordinary::trace(3, &err.to_string()).unwrap();
                }
            }
        }

        Ok(())
    })?;

    Ok(())
}