use std::error::Error;
use std::sync::Arc;

use bytes::Bytes;
use cbwaw::Auth;
use gobetween::Integration;
use parking_lot::{Mutex, RwLock};

use configinator::ActionConfig;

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

#[derive(Clone)]
pub struct Action {
    pub idx: u8,
    pub config: ActionConfig,

    module: Arc<RwLock<Option<Module>>>,
    engine: Engine,

    auth: Arc<Auth>,
    storage: Arc<Storage>,
    integrations: Arc<Vec<Integration>>,
}

impl Action {
    pub fn new(
        src: Option<Bytes>,
        engine: Engine,
        config: ActionConfig,
        auth: Arc<Auth>,
        storage: Arc<Storage>,
        integrations: Arc<Vec<Integration>>,
    ) -> Result<Self, Box<dyn Error>> {
        let module = if let Some(src) = src {
            Arc::new(RwLock::new(Some(Module::new(&engine, src)?)))
        } else {
            Arc::new(RwLock::new(None))
        };

        Ok(Self {
            idx: config.idx,
            config,

            module,
            engine,

            auth,
            storage,
            integrations,
        })
    }

    pub fn set_wasm(&self, src: &[u8]) -> Result<(), Box<dyn Error>> {
        self.storage
            .put_artifact(self.idx, ArtifactKind::Action, src)?;

        let mut module = self.module.write();
        *module = Some(Module::new(&self.engine, src)?);

        Ok(())
    }

    pub fn invoke(&self, args: Bytes, actions: &Arc<Vec<Action>>) -> Result<Bytes, Box<dyn Error>> {
        let root = flexbuffers::Reader::get_root(&args[..])?;

        // todo: verify the payload against config

        self.wasm(&args.to_vec(), actions)
    }

    pub fn wasm(
        &self,
        args: &Vec<u8>,
        actions: &Arc<Vec<Action>>,
    ) -> Result<Bytes, Box<dyn Error>> {
        let mut linker = Linker::new(&self.engine);
        add_to_linker(&mut linker, |s| s)?;

        // todo: remove `inherit_stdio`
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

        // todo: check config, only include if has access
        let auth = self.auth.clone();

        linker.func_wrap(
            "env",
            "auth_set_token_fields",
            move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i64 {
                if let Some(payload) = read_wasm_mem(&mut caller, ptr, len) {
                    // flexbuffer?
                    // auth.set_token_fields(username, fields);
                }

                0
            },
        )?;

        // todo: check config, only include if has access
        let storage = self.storage.clone();

        linker.func_wrap(
            "env",
            "storage_insert",
            move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i64 {
                if let Some(payload) = read_wasm_mem(&mut caller, ptr, len) {
                    // todo: check insert operation against allowed model indexes
                    // match storage.insert(payload.into()) {
                    //     Ok(val) => {
                    //         if let Some(res) = write_wasm_mem(&mut caller, &val) {
                    //             return res;
                    //         }
                    //     }
                    //     Err(err) => {
                    //         return 0;
                    //     }
                    // }
                }

                0
            },
        )?;

        // todo: check config, only include if has access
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

        // todo: check config, only include if has access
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

        // todo: check config, only include if has access
        let integrations = self.integrations.clone();

        linker.func_wrap(
            "env",
            "integration",
            move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i64 {
                if let Some(payload) = read_wasm_mem(&mut caller, ptr, len) {
                    let idx = payload[0];
                    // todo: check access to this integration

                    if let Some(integration) = integrations.get(idx as usize) {
                        let payload = Bytes::copy_from_slice(&payload[1..]);

                        // if let Ok(val) = integration.flexbuffer(&payload) {
                        //     if let Some(res) = write_wasm_mem(&mut caller, &val[..]) {
                        //         return res;
                        //     }
                        // }
                    }
                }

                0
            },
        )?;

        // todo: check config, only include if has access
        let actions = actions.clone();

        linker.func_wrap(
            "env",
            "action",
            move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i64 {
                if let Some(payload) = read_wasm_mem(&mut caller, ptr, len) {
                    let idx = payload[0];
                    // todo: check access to this action

                    if let Some(action) = actions.get(idx as usize) {
                        let args = Bytes::copy_from_slice(&payload[1..]);
                        if let Ok(val) = action.invoke(args, &actions) {
                            if let Some(res) = write_wasm_mem(&mut caller, &val) {
                                return res;
                            }
                        }
                    }
                }

                0
            },
        )?;

        if let Some(module) = &*self.module.read() {
            linker.module(&mut store, "", &module)?;
        }

        linker
            .get_default(&mut store, "")?
            .typed::<(), ()>(&store)?
            .call(&mut store, ())?;

        let out = out.lock();
        Ok(Bytes::copy_from_slice(&out.clone()[..]))
    }
}
