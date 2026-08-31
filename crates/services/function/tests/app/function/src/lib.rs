wit_bindgen::generate!({
    path: [".ordinary/function/wit"],
    world: "ordinary:function/component",
    generate_all,
});

use ordinary::host::context::Ctx;
use ordinary::host::types::{Body, Code, Metadata};

use exports::ordinary::guest::component::Guest;
use ordinary::guest::types::{Claims, ObjName, Params};

use ordinary::function::io::output_to_bytes;

struct Component;

impl Guest for Component {
    fn setup() -> Result<(), String> {
        Ok(())
    }

    fn call(_: Ctx, input: Params, _: Option<Claims>) -> Result<(ObjName, Code, Metadata), String> {
        Ok((
            ObjName {
                obj_field1: vec![],
                obj_field0: input.name,
            },
            0,
            vec![],
        ))
    }

    fn render(
        _: Ctx,
        params: ObjName,
        code: Code,
        mut metadata: Metadata,
    ) -> Result<(Body, Code, Metadata), String> {
        metadata.push(("content-type".into(), "application/json".into()));
        Ok((output_to_bytes(&params), code, metadata))
    }
}

export!(Component);
