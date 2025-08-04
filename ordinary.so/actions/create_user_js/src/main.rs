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
                  setTokenClaims(account, claims) {
                    // todo start: remove stringify when https://github.com/rquickjs/rquickjs-serde/issues/1 is resolved
                    globalThis.__setTokenClaims(account, JSON.stringify(claims));
                  },
  insertUserModel(obj) {
    // todo: remove stringify when https://github.com/rquickjs/rquickjs-serde/issues/1 is resolved
    globalThis.__insertUserModel(JSON.stringify(obj));
    return globalThis.__insertUserModelResult;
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
        if let Ok(params) = ordinary::recv_in() {
            if let Ok(params) = rquickjs_serde::to_value(ctx.clone(), params) {
                global.set("__params", params)?;
            }
        }
        
                        global.set(
                            "__setTokenClaims",
                            Function::new(
                                ctx.clone(),
                                |_ctx: Ctx, account: String, claims: String| -> Result<()> {
                                    // todo start: switch to rquickjs_serde when https://github.com/rquickjs/rquickjs-serde/issues/1 is resolved
                                    let claims: ordinary::Claims =
                                        serde_json::from_str(&claims).expect("failed to deserialize claims");
                
                                    ordinary::set_claims(&account, claims).expect("claims not set");
                
                                    Ok(())
                                },
                            )?
                            .with_name("__setTokenClaims"),
                        )?;
        global.set(
            "__insertUserModel",
            Function::new(ctx.clone(), |ctx: Ctx, val: String| -> Result<()> {
                // todo start: switch to rquickjs_serde when https://github.com/rquickjs/rquickjs-serde/issues/1 is resolved
                let object: ordinary::WriteUser =
                    serde_json::from_str(val.as_str()).expect("failed to deserialize object");

                if let Ok(uuid) = ordinary::insert_user_model(object) {
                    let global = ctx.globals();
                    global.set("__insertUserModelResult", uuid.to_vec())?;
                }

                Ok(())
            })?
            .with_name("__insertUserModel"),
        )?;
        match ctx.eval::<Value<'_>, _>(JS) {
            Ok(ret) => {
                match rquickjs_serde::from_value::<()>(ret) {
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