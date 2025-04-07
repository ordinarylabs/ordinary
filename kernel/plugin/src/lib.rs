use std::collections::BTreeMap;
use std::error::Error;
use std::sync::Arc;

use parking_lot::Mutex;
use reqwest::Request;

use wasi_common::{
    sync::{add_to_linker, WasiCtxBuilder},
    WasiCtx,
};
use wasmtime::{
    AsContext, AsContextMut, Caller, Engine, Extern, Linker, Memory, MemoryType, Module, Store,
};

use saferlmdb::{
    self as lmdb, put, Database, DatabaseOptions, EnvBuilder, Environment, ReadTransaction, Stat,
    WriteTransaction,
};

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

/// Plugins are the "bread and butter" of reusability
/// and code sharing in the context of the Ordinary Framework.
///
/// Leveraging WASM and providing a limited set of "host functions"
/// it should be easy to build out shims for most of the languages
/// developers might want to run server-side (Rust, Go, Kotlin, C#, C, C++)
/// with paths to adding support for JavaScript, Python and Ruby.
///
/// supported operations (within a plugin)
/// - kv_store_put
/// - kv_store_get
/// - kv_store_delete
///
/// todo:
/// - request_execute
/// - request_execute_with_args
pub struct Plugin {
    module: Module,
    engine: Engine,

    /// should be configured to pull from a
    /// secrets manager, or injected by the host.
    ///
    /// secrets are external to the WASM modules'
    /// memory, and not directly accessible by 3rd
    /// party code/community plugins.
    secrets: BTreeMap<&'static str, &'static [u8]>,

    /// predefined in the Ordinary.toml
    /// used to call out to external services
    /// (i.e payment providers, external REST APIs).
    ///
    /// bodies and headers may be modifiable at call-time
    /// if needed (TBD).
    requests: BTreeMap<&'static str, Request>,

    /// dedicated KV store that is only accessible
    /// from this plugin, and is isolated from the primary
    /// storage mechanism.
    ///
    /// useful for building out a stateful plugin, or
    /// as a caching mechanism for plugins that leverage
    /// external APIs.
    kv_store: Arc<Database<'static>>,
    env: Arc<Environment>,
}

impl Plugin {
    pub fn new(name: &'static str, src: &[u8], engine: Engine) -> Result<Self, Box<dyn Error>> {
        let module = Module::new(&engine, src)?;

        std::fs::create_dir_all(&format!("./{}", name))?;

        let env = Arc::new(unsafe {
            let mut env_builder = EnvBuilder::new().unwrap();
            env_builder.set_maxreaders(126).unwrap();
            env_builder.set_mapsize(10485760).unwrap();
            env_builder.set_maxdbs(6).unwrap();
            env_builder
                .open(
                    &format!("./{}", name),
                    saferlmdb::open::Flags::empty(),
                    0o600,
                )
                .unwrap()
        });

        let kv_store = Arc::new(Database::open(
            env.clone(),
            None,
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        Ok(Self {
            module,
            engine,

            env,

            secrets: BTreeMap::new(),
            requests: BTreeMap::new(),

            kv_store,
        })
    }

    pub fn invoke_module(&self, args: &Option<Vec<u8>>) -> Result<Vec<u8>, Box<dyn Error>> {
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
                if let Some(args) = args.clone() {
                    if let Some(res) = write_wasm_mem(&mut caller, &args) {
                        return res;
                    }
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

        let env = self.env.clone();
        let kv_store = self.kv_store.clone();

        linker.func_wrap(
            "env",
            "kv_store_put",
            move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i32 {
                if let Some(key_val) = read_wasm_mem(&mut caller, ptr, len) {
                    if let Ok(txn) = WriteTransaction::new(env.clone()) {
                        {
                            let mut access = txn.access();

                            // keys can only be max of 255 bytes long
                            let key_len = key_val[0] as usize;

                            match access.put(
                                &kv_store.clone(),
                                &key_val[1..key_len],
                                &key_val[key_len..],
                                put::Flags::empty(),
                            ) {
                                Ok(_) => (),
                                Err(_) => return 0,
                            }
                        }

                        match txn.commit() {
                            Ok(_) => return 1,
                            Err(_) => return 0,
                        }
                    }
                }

                0
            },
        )?;

        let env = self.env.clone();
        let kv_store = self.kv_store.clone();

        linker.func_wrap(
            "env",
            "kv_store_get",
            move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i64 {
                if let Some(key) = read_wasm_mem(&mut caller, ptr, len) {
                    if let Ok(txn) = ReadTransaction::new(env.clone()) {
                        let access = txn.access();

                        match access.get(&kv_store.clone(), &key) {
                            Ok(val) => {
                                if let Some(res) = write_wasm_mem(&mut caller, &val) {
                                    return res;
                                }
                            }
                            Err(_) => return 0,
                        }
                    }
                }

                0
            },
        )?;

        let env = self.env.clone();
        let kv_store = self.kv_store.clone();

        linker.func_wrap(
            "env",
            "kv_store_delete",
            move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i32 {
                if let Some(key) = read_wasm_mem(&mut caller, ptr, len) {
                    if let Ok(txn) = WriteTransaction::new(env.clone()) {
                        {
                            let mut access = txn.access();

                            match access.del_key(&kv_store.clone(), &key) {
                                Ok(_) => (),
                                Err(_) => return 0,
                            }
                        }

                        match txn.commit() {
                            Ok(_) => return 1,
                            Err(_) => return 0,
                        }
                    }
                }

                0
            },
        )?;

        linker.module(&mut store, "", &self.module)?;

        linker
            .get_default(&mut store, "")?
            .typed::<(), ()>(&store)?
            .call(&mut store, ())?;

        let out = out.lock();
        Ok(out.clone())
    }
}
