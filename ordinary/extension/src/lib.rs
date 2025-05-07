use std::error::Error;
use std::sync::Arc;

use bytes::Bytes;
use notatype::Kind;
use parking_lot::{Mutex, RwLock};

use serde::{Deserialize, Serialize};
use stewball::{ArtifactKind, Storage};
use wasi_common::{
    WasiCtx,
    sync::{WasiCtxBuilder, add_to_linker},
};
use wasmtime::{
    AsContext, AsContextMut, Caller, Extern, Linker, Memory, MemoryType, Module, Store,
};

pub use wasmtime::Engine;

#[inline(always)]
fn read_wasm_mem(caller: &mut Caller<'_, WasiCtx>, ptr: i32, len: i32) -> Option<Vec<u8>> {
    let mem = match caller.get_export("memory") {
        Some(Extern::Memory(mem)) => mem,
        _ => return None,
    };

    let mut buf = vec![0u8; len as usize];

    match mem.read(caller.as_context_mut(), ptr as usize, &mut buf) {
        Ok(_) => Some(buf),
        Err(_) => None,
    }
}

#[inline(always)]
fn write_wasm_mem(caller: &mut Caller<'_, WasiCtx>, bytes: &[u8]) -> Option<i64> {
    let alloc = match caller.get_export("alloc") {
        Some(Extern::Func(malloc)) => match malloc.typed::<i32, i32>(caller.as_context()) {
            Ok(malloc) => malloc,
            Err(_) => return None,
        },
        _ => return None,
    };

    let len = bytes.len();

    let ptr = match alloc.call(caller.as_context_mut(), len as i32) {
        Ok(ptr) => ptr,
        _ => return None,
    };

    let mem = match caller.get_export("memory") {
        Some(Extern::Memory(mem)) => mem,
        _ => return None,
    };

    match mem.write(caller.as_context_mut(), ptr as usize, bytes) {
        Ok(_) => {}
        Err(_) => return None,
    };

    let ptr64 = (ptr as i64) << 32;
    let len64 = len as i64;
    Some(ptr64 | len64)
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum ExtensionLang {
    Rust,
    JavaScript,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum ExtensionVisibility {
    Public,
    Internal,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum ExtensionAccessModelOps {
    Create,
    Read,
    Update,
    Delete,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum ExtensionAccess {
    Model {
        name: String,
        ops: Vec<ExtensionAccessModelOps>,
    },
    Integration {
        name: String,
    },
    Extension {
        name: String,
    },
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ExtensionConfig {
    pub name: String,
    pub lang: ExtensionLang,
    pub dir_path: String,
    pub visibility: ExtensionVisibility,
    pub access: Vec<ExtensionAccess>,
    pub accepts: Kind,
    pub returns: Kind,
}

#[derive(Clone)]
pub struct Extension {
    pub idx: u8,
    pub config: ExtensionConfig,

    module: Arc<RwLock<Module>>,
    engine: Engine,

    storage: Arc<Storage>,
    extensions_caller: flume::Sender<(u8, Bytes, oneshot::Sender<Bytes>)>,
    integrations_caller: flume::Sender<(u8, Bytes, oneshot::Sender<Bytes>)>,
}

impl Extension {
    pub fn new(
        idx: u8,
        src: &[u8],
        engine: Engine,
        config: ExtensionConfig,
        storage: Arc<Storage>,
        extensions_caller: flume::Sender<(u8, Bytes, oneshot::Sender<Bytes>)>,
        integrations_caller: flume::Sender<(u8, Bytes, oneshot::Sender<Bytes>)>,
    ) -> Result<Self, Box<dyn Error>> {
        let module = Arc::new(RwLock::new(Module::new(&engine, src)?));

        Ok(Self {
            idx,
            config,

            module,
            engine,

            storage,

            extensions_caller,
            integrations_caller,
        })
    }

    pub fn set_extension(&mut self, src: &[u8]) -> Result<(), Box<dyn Error>> {
        self.storage
            .put_artifact(self.idx, ArtifactKind::Extension, src)?;

        let mut module = self.module.write();
        *module = Module::new(&self.engine, src)?;

        Ok(())
    }

    pub fn execute(&self, args: &Vec<u8>) -> Result<Bytes, Box<dyn Error>> {
        let mut linker = Linker::new(&self.engine);
        add_to_linker(&mut linker, |s| s)?;

        let wasi = WasiCtxBuilder::new().inherit_stdio().build();

        let mut store = Store::new(&self.engine, wasi);

        let memory_ty = MemoryType::new(1, None);
        Memory::new(&mut store, memory_ty)?;

        let args = args.clone();

        linker.func_wrap(
            "env",
            "host_get_input",
            move |mut caller: Caller<'_, WasiCtx>| -> i64 {
                let args = args.clone();
                if let Some(res) = write_wasm_mem(&mut caller, &args) {
                    return res;
                }

                0
            },
        )?;

        let out = Arc::new(Mutex::new(vec![]));
        let out_clone = Arc::clone(&out);

        linker.func_wrap(
            "env",
            "host_set_output",
            move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i32 {
                if let Some(buf) = read_wasm_mem(&mut caller, ptr, len) {
                    let mut out = out_clone.lock();
                    *out = buf;

                    return 1;
                }

                0
            },
        )?;

        let storage = self.storage.clone();

        // if has write access {
        linker.func_wrap(
            "env",
            "storage_create",
            move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i64 {
                if let Some(payload) = read_wasm_mem(&mut caller, ptr, len) {
                    match storage.insert(payload.into()) {
                        Ok(val) => {
                            if let Some(res) = write_wasm_mem(&mut caller, &val) {
                                return res;
                            }
                        }
                        Err(err) => {
                            return 0;
                        }
                    }
                }

                0
            },
        )?;

        let storage = self.storage.clone();

        linker.func_wrap(
            "env",
            "storage_query",
            move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i64 {
                if let Some(payload) = read_wasm_mem(&mut caller, ptr, len) {
                    match storage.query(payload.into()) {
                        // ?? this is the flexbuffer version
                        // ?? the JSON style will need to be supported
                        // ?? when languages other than Rust/C++ are used
                        Ok(val) => match val.flexbuffer() {
                            Ok(val) => {
                                if let Some(res) = write_wasm_mem(&mut caller, &val) {
                                    return res;
                                }
                            }
                            Err(err) => {
                                return 0;
                            }
                        },
                        Err(err) => {
                            return 0;
                        }
                    }
                }

                0
            },
        )?;

        let storage = self.storage.clone();

        linker.func_wrap(
            "env",
            "storage_delete",
            move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i32 {
                if let Some(payload) = read_wasm_mem(&mut caller, ptr, len) {
                    match storage.delete(payload.into()) {
                        Ok(_) => return 1,
                        Err(err) => {
                            return 0;
                        }
                    }
                }

                0
            },
        )?;

        let integration_caller = self.integrations_caller.clone();

        linker.func_wrap(
            "env",
            "integration",
            move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i64 {
                if let Some(payload) = read_wasm_mem(&mut caller, ptr, len) {
                    let idx = payload[0];
                    // todo: check access to this integration

                    let payload = Bytes::copy_from_slice(&payload[1..]);

                    let (tx, rx) = oneshot::channel();

                    if let Err(err) = integration_caller.send((idx, payload, tx)) {
                        return 0;
                    }

                    match rx.recv() {
                        Ok(val) => {
                            if let Some(res) = write_wasm_mem(&mut caller, &val) {
                                return res;
                            }
                        }
                        Err(err) => {
                            return 0;
                        }
                    }
                }

                0
            },
        )?;

        let extensions_caller = self.extensions_caller.clone();

        linker.func_wrap(
            "env",
            "extension",
            move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i64 {
                if let Some(payload) = read_wasm_mem(&mut caller, ptr, len) {
                    let idx = payload[0];
                    // todo: check access to this extension

                    let payload = Bytes::copy_from_slice(&payload[1..]);

                    let (tx, rx) = oneshot::channel();

                    if let Err(err) = extensions_caller.send((idx, payload, tx)) {
                        return 0;
                    }

                    match rx.recv() {
                        Ok(val) => {
                            if let Some(res) = write_wasm_mem(&mut caller, &val) {
                                return res;
                            }
                        }
                        Err(err) => {
                            return 0;
                        }
                    }
                }

                0
            },
        )?;

        linker.module(&mut store, "", &self.module.read())?;

        linker
            .get_default(&mut store, "")?
            .typed::<(), ()>(&store)?
            .call(&mut store, ())?;

        let out = out.lock();
        Ok(Bytes::copy_from_slice(&out.clone()[..]))
    }
}
