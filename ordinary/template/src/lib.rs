use axum::http::HeaderMap;
use bytes::Bytes;
use configinator::{
    ContentDefinition, ModelConfig, TemplateAuthHeader, TemplateConfig, TemplateRefFieldBind,
};
use notatype::{ActionOp, ActionRes};
use std::sync::Arc;
use std::{collections::BTreeMap, error::Error};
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

use base64::{Engine as B64Engine, engine::general_purpose::STANDARD as b64};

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

#[derive(Clone)]
pub struct Template {
    pub idx: u8,
    pub config: TemplateConfig,

    engine: Engine,
    module: Arc<RwLock<Option<Module>>>,

    storage: Arc<Storage>,
    action_tx: flume::Sender<(ActionOp, oneshot::Sender<ActionRes>)>,
    integration_tx: flume::Sender<(u8, Bytes, oneshot::Sender<Bytes>)>,

    /// ref idx, model/def idx, model/def field idx
    queries: Option<Vec<(u8, u8, u8, ModelOrContent, QueryKind)>>,
}

#[derive(Clone)]
enum QueryKind {
    /// path position,
    Segment(usize),
    /// param name
    Param(String),
    /// token field idx
    Token(u8),
}

#[derive(Clone)]
enum Include {
    Field(u8),
    Fields(
        u8,
        // must be sorted
        Vec<Include>,
    ),
}

fn process_include(
    include: &Include,
    builder: &mut flexbuffers::VectorBuilder,
    reader: &flexbuffers::VectorReader<&[u8]>,
) {
    match include {
        Include::Field(idx) => {
            let val = reader.idx(*idx as usize).buffer();
            builder.push(val);
        }
        Include::Fields(idx, fields) => {
            let mut nested = builder.start_vector();
            let reader = reader.idx(*idx as usize).as_vector();

            for field in fields {
                process_include(field, &mut nested, &reader);
            }

            nested.end_vector();
        }
    }
}

#[derive(Clone)]
enum ModelOrContent {
    Model(Include),
    Content(Include),
}

impl Template {
    pub fn new(
        idx: u8,
        src: Option<Bytes>,

        config: TemplateConfig,
        model_map: &BTreeMap<String, &ModelConfig>,
        content_map: &BTreeMap<String, &ContentDefinition>,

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

        // todo: pre-build queries based on bindings

        let mut queries = vec![];

        if let Some(content_refs) = &config.content {
            for content_ref in content_refs {
                if let Some(content_def) = content_map.get(&content_ref.name) {
                    // content_ref
                    // content_def

                    let mut def_fields_map = BTreeMap::new();

                    for field in &content_def.fields {
                        def_fields_map.insert(field.name.clone(), field);
                    }

                    for ref_field in &content_ref.fields {
                        if let Some(def_field) = def_fields_map.get(&ref_field.name) {
                            // ref_field
                            // def_field

                            if let Some(binding) = &ref_field.bind {
                                match binding {
                                    TemplateRefFieldBind::Segment { name } => {

                                        // set the path index for this content ref
                                    }
                                    TemplateRefFieldBind::Param { name } => {
                                        // set the param check for this content ref
                                    }
                                    TemplateRefFieldBind::Token { field } => {
                                        // set the token field for this content ref
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Some(model_refs) = &config.models {
            for model_ref in model_refs {
                for field in &model_ref.fields {
                    if let Some(binding) = &field.bind {
                        match binding {
                            TemplateRefFieldBind::Segment { name } => {
                                // set the path index for this model ref
                            }
                            TemplateRefFieldBind::Param { name } => {
                                // set the param check for this model ref
                            }
                            TemplateRefFieldBind::Token { field } => {
                                // set the token field for this model ref
                            }
                        }
                    }
                }
            }
        }

        Ok(Template {
            idx,
            config,
            engine,
            module,
            storage,
            action_tx,
            integration_tx,

            queries: if queries.len() > 0 {
                // todo: sort based on ref_idx
                Some(queries)
            } else {
                None
            },
        })
    }

    // accepts token + bound arguments and then uses config to go request all the stuff
    pub async fn query(&self, payload: Bytes) -> Result<Bytes, Box<dyn Error>> {
        if self.config.auth.is_some() {
            // todo: check token
        }

        if let Some(queries) = &self.queries {
            let mut builder = flexbuffers::Builder::default();
            let mut vec_builder = builder.start_vector();

            // ?? already sorted by ref idx
            for (ref_idx, mod_def_idx, field_idx, mod_or_con, _) in queries {
                match mod_or_con {
                    ModelOrContent::Model(include) => {
                        // todo: use the real indexed value retrieved from the query
                        let indexed_val = [0u8];

                        let model_item = self.storage.query_by_index(
                            *mod_def_idx,
                            *field_idx,
                            &indexed_val[..],
                        )?;

                        let root = flexbuffers::Reader::get_root(&model_item[..])?;

                        process_include(include, &mut vec_builder, &root.as_vector());
                    }
                    ModelOrContent::Content(include) => {
                        // todo: use the real field value retrieved from the query
                        let field_val = [0u8];

                        let content_obj = self.storage.get_content_object(
                            *mod_def_idx,
                            *field_idx,
                            &field_val[..],
                        )?;

                        let root = flexbuffers::Reader::get_root(&content_obj[..])?;

                        process_include(include, &mut vec_builder, &root.as_vector());
                    }
                }
            }

            vec_builder.end_vector();

            return Ok(Bytes::copy_from_slice(builder.view()));
        }
        // loop through all the content requests
        // loop through all the model requests

        // get all the async services stuff
        // produces the data as flexbuffer
        Ok(Bytes::new())
    }

    pub async fn render(
        &self,
        path: String,
        headers: HeaderMap,
        params: Option<String>,
    ) -> Result<(String, Bytes), Box<dyn Error>> {
        // todo: get bound arguments out of path params

        if let Some(auth) = &self.config.auth {
            match auth {
                TemplateAuthHeader::Cookie => {}
                TemplateAuthHeader::Authorization => {
                    let token = match headers.get("authorization") {
                        Some(hv) => match hv.to_str() {
                            Ok(s) => {
                                let token = b64.decode(&s)?;
                                Some(token)
                            }
                            Err(err) => {
                                println!("{err}");
                                None
                            }
                        },
                        None => None,
                    };
                }
                TemplateAuthHeader::AuthorizationOrCookie => {}
            }
        }

        // if self.config.route

        // todo: shift this up to a map
        // for field in self.config.fields {
        //     if field.
        // }

        // let decoded_token = b64.decode(&token);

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
