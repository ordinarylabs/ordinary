wit_bindgen::generate!({
    path: ".ordinary/index/wit",
    world: "ordinary:function/component",
    generate_all,
});

use ordinary::host::types::{Body, Code, Metadata};
use ordinary::host::context::Ctx;

use exports::ordinary::guest::component::Guest;
use ordinary::guest::types::{Input, Output, Claims};

use ordinary::function::io::output_to_bytes;
use ordinary::function::utils::get_csp_hashes;

use askama::Template;

#[derive(Template)]
#[template(path = "index.html")]
struct HtmlTemplate {
    ctx: Ctx,
    res: Output,
}

struct Component;

impl Guest for Component {
    fn setup() -> Result<(), String> {
        Ok(())
    }

    fn call(_: Ctx, input: Input, _: Option<Claims>) -> Result<(Output, Code, Metadata), String> {
        Ok((input, 0, vec![]))
    }

    fn render(
        ctx: Ctx,
        res: Output,
        code: Code,
        mut metadata: Metadata,
    ) -> Result<(Body, Code, Metadata), String> {
        if code == 0 {
            if let Some(accept) = ctx.req().headers().get("accept") && accept.contains("text/html") {
                // send HTML template in response if `text/html`
                // included on `Accept` header.

                let mut rendered = Vec::new();

                HtmlTemplate { ctx, res }
                    .write_into(&mut rendered)
                    .map_err(|err| err.to_string())?;

                if let Some(csp_hashes) = get_csp_hashes("index.html") {
                    metadata.push(("csp-hashes".into(), csp_hashes));
                }

                metadata.push(("content-type".into(), "text/html".into()));
                Ok((rendered, 200, metadata))
            } else {
                // defaults to JSON responses for HTTP invocation.
                // when code is 0 (default), serialization is delegated to host.
                metadata.push(("content-type".into(), "application/json".into()));
                Ok((output_to_bytes(res), code, metadata))
            }
        } else {
            metadata.push(("content-type".into(), "application/octet-stream".into()));
            Ok((output_to_bytes(res), code, metadata))
        }
    }
}

export!(Component);