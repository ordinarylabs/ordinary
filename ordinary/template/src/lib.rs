use bytes::Bytes;
use notatype::{ActionOp, ActionRes};
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::sync::Arc;
use stewball::{ArtifactKind, Storage};

use parking_lot::{Mutex, RwLock};

use wasi_common::{
    WasiCtx,
    sync::{WasiCtxBuilder, add_to_linker},
};
use wasmtime::{
    AsContext, AsContextMut, Caller, Extern, Linker, Memory, MemoryType, Module, Store,
};

pub use wasmtime::Engine;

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

#[derive(Deserialize, Serialize, Clone)]
pub enum TemplateCache {
    Never,
    Static,
    Computed,
}

#[derive(Deserialize, Serialize, Clone)]
pub enum TemplateFieldBind {
    Token { field: String },
    Segment { name: String },
    Param { name: String },
}

#[derive(Deserialize, Serialize, Clone)]
pub struct TemplateModelField {
    pub name: String,
    pub bind: Option<TemplateFieldBind>,
    pub fields: Option<Vec<TemplateModelField>>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct TemplateModel {
    pub name: String,
    pub fields: Vec<TemplateModelField>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct TemplateField {
    pub name: String,
    pub value: String,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct TemplateContentField {
    pub name: String,
    pub bind: Option<TemplateFieldBind>,
    pub fields: Option<Vec<TemplateModelField>>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct TemplateContent {
    pub name: String,
    pub fields: Vec<TemplateContentField>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct TemplateConfig {
    pub name: String,
    pub path: String,
    pub mime: String,
    pub route: String,
    pub cache: Option<TemplateCache>,
    pub globals: Option<Vec<String>>,
    pub fields: Option<Vec<TemplateField>>,
    pub models: Option<Vec<TemplateModel>>,
    pub content: Option<Vec<TemplateContent>>,
}

#[derive(Clone)]
pub struct Template {
    pub idx: u8,
    pub config: TemplateConfig,

    engine: Engine,
    module: Arc<RwLock<Option<Module>>>,

    storage: Arc<Storage>,
    action_tx: flume::Sender<(ActionOp, oneshot::Sender<ActionRes>)>,
    integration_tx: flume::Sender<(u8, Bytes, oneshot::Sender<Bytes>)>,
}

impl Template {
    pub fn new(
        idx: u8,
        src: Option<Bytes>,
        config: TemplateConfig,
        engine: Engine,
        storage: Arc<Storage>,
        action_tx: flume::Sender<(ActionOp, oneshot::Sender<ActionRes>)>,
        integration_tx: flume::Sender<(u8, Bytes, oneshot::Sender<Bytes>)>,
    ) -> Result<Template, Box<dyn Error>> {
        let module = if let Some(src) = src {
            Arc::new(RwLock::new(Some(Module::new(&engine, src)?)))
        } else {
            Arc::new(RwLock::new(None))
        };

        Ok(Template {
            idx,
            config,
            engine,
            module,
            storage,
            action_tx,
            integration_tx,
        })
    }

    // accepts token + path + params and then uses config to go request all the stuff
    pub async fn query(&self, payload: Bytes) -> Result<Bytes, Box<dyn Error>> {
        // get all the async services stuff
        // produces the data as flexbuffer
        Ok(Bytes::new())
    }

    pub async fn render(
        &self,
        path: String,
        token: Option<String>,
        params: Option<String>,
    ) -> Result<(String, Bytes), Box<dyn Error>> {
        // translate into query payload
        let result = self.query(Bytes::new()).await?;

        let rendered = self.wasm(&result.to_vec())?;

        Ok((self.config.mime.clone(), rendered))
    }

    pub fn set_wasm(&self, src: &[u8]) -> Result<(), Box<dyn Error>> {
        self.storage
            .put_artifact(self.idx, ArtifactKind::Template, src)?;

        let mut module = self.module.write();
        *module = Some(Module::new(&self.engine, src)?);

        Ok(())
    }

    fn wasm(&self, args: &Vec<u8>) -> Result<Bytes, Box<dyn std::error::Error>> {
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
