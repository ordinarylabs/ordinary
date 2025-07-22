/// generated
use rustpython::vm::{
    PyObject, PyPayload, PyResult, TryFromBorrowedObject, VirtualMachine, pyclass, pymodule,
};

#[pymodule]
mod ordinary_py {
    use super::*;
    use rustpython::vm::{PyObjectRef, convert::ToPyObject};

    #[derive(Debug, Clone)]
    struct NumVec(Vec<i32>);

    impl ToPyObject for NumVec {
        fn to_pyobject(self, vm: &VirtualMachine) -> PyObjectRef {
            let list = self.0.into_iter().map(|e| vm.new_pyobj(e)).collect();
            vm.ctx.new_list(list).to_pyobject(vm)
        }
    }

    #[pyattr]
    #[pyclass(module = "ordinary_py", name = "RustStruct")]
    #[derive(Debug, PyPayload)]
    struct RustStruct {
        numbers: NumVec,
    }

    #[pyclass]
    impl RustStruct {
        #[pygetset]
        fn numbers(&self) -> NumVec {
            self.numbers.clone()
        }

        #[pymethod]
        fn print_in_rust_from_python(&self) {
            println!("Calling a rust method from python");
        }
    }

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
    "from ordinary_py import get_input\nimport json\n",
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/main.py")),
    "\nparams, claims = get_input()
    json.dumps(main(json.loads(params), json.loads(claims)))"
);

fn print(lvl: u8, s: String) {
    ordinary::trace(lvl, &s).unwrap();
}

fn main() -> rustpython_vm::PyResult<()> {
    let interpreter = rustpython::InterpreterConfig::new()
        .init_hook(Box::new(|vm| {
            vm.add_native_module("ordinary_py".to_owned(), Box::new(ordinary_py::make_module));
        }))
        .interpreter();

    interpreter.enter(|vm| {
        let scope = vm.new_scope_with_builtins();
        let code_obj = vm
            .compile(
                PY_SOURCE,
                rustpython_vm::compiler::Mode::Exec,
                "<embedded>".to_owned(),
            )
            .map_err(|err| vm.new_syntax_error(&err, Some(PY_SOURCE)))?;

        let result = vm.run_code_obj(code_obj, scope)?;

        let str_result = result.str(&vm)?;

        let out: [u8; 16] =
            serde_json::from_str(str_result.as_str()).expect("failed to deserialize output");

        if let Err(err) = ordinary::send_out(out) {
            ordinary::trace(3, &err.to_string()).unwrap();
        }

        Ok(())
    })
}
