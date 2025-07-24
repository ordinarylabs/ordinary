/// generated
use rustpython_vm::{PyResult, VirtualMachine, pymodule};

#[pymodule]
mod logger {
    use super::*;

    #[pyfunction]
    fn info(s: String, _vm: &VirtualMachine) -> PyResult<()> {
        ordinary::trace(1, &s).unwrap();
        Ok(())
    }
}

#[pymodule]
mod ordinary_py {
    use super::*;

    #[pyfunction]
    fn get_input(_vm: &VirtualMachine) -> PyResult<(String, String)> {
        match ordinary::recv_in() {
            Ok((params, claims)) => Ok((
                serde_json::to_string(&params).expect("failed to serialize params"),
                serde_json::to_string(&claims).expect("failed to serialize claims"),
            )),
            Err(err) => {
                ordinary::trace(3, &err.to_string()).unwrap();
                Ok((String::new(), String::new()))
            }
        }
    }
}

const PY_SOURCE: &'static str = concat!(
    "import logger
from ordinary_py import get_input
logger.info(\"runs at all\")
import json
",
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/main.py")),
    "
logger.info(\"before get_input call\")
params, claims = get_input()
logger.info(\"before main call\")
json.dumps(main(json.loads(params), json.loads(claims)))"
);

fn main() -> rustpython_vm::PyResult<()> {
    ordinary::trace(2, "before interpreter").unwrap();

    let interpreter = rustpython_vm::Interpreter::with_init(Default::default(), |vm| {
        vm.add_native_module("logger".to_owned(), Box::new(logger::make_module));
        vm.add_native_module("ordinary_py".to_owned(), Box::new(ordinary_py::make_module));
        vm.add_native_modules(rustpython_stdlib::get_module_inits());
    });

    ordinary::trace(2, "before vm").unwrap();

    interpreter.enter(|vm| {
        let scope = vm.new_scope_with_builtins();

        ordinary::trace(2, "before compile").unwrap();

        let code_obj = vm
            .compile(
                PY_SOURCE,
                rustpython_vm::compiler::Mode::BlockExpr,
                "<embedded>".to_owned(),
            )
            .map_err(|err| vm.new_syntax_error(&err, Some(PY_SOURCE)))?;

        ordinary::trace(2, "before run").unwrap();

        let result = match vm.run_code_obj(code_obj, scope) {
            Ok(r) => Ok(r),
            Err(err) => {
                ordinary::trace(3, &format!("{:?}", err)).unwrap();
                return Err(err);
            }
        }?;

        ordinary::trace(2, "before result").unwrap();

        let str_result = match result.str(&vm) {
            Ok(r) => Ok(r),
            Err(err) => {
                ordinary::trace(3, &format!("{:?}", err)).unwrap();
                return Err(err);
            }
        }?;

        ordinary::trace(2, "before out").unwrap();

        let out: [u8; 16] =
            serde_json::from_str(str_result.as_str()).expect("failed to deserialize output");

        if let Err(err) = ordinary::send_out(out) {
            ordinary::trace(3, &err.to_string()).unwrap();
        }

        Ok(())
    })
}
