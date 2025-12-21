#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::missing_errors_doc, clippy::cast_sign_loss)]

use hashbrown::{HashMap, HashSet};
use std::sync::Arc;
use std::vec;
use std::{collections::BTreeMap, error::Error};

use bytes::{BufMut, Bytes, BytesMut};
use cbwaw::Auth;
use gobetween::Integration;
use notatype::{Field, Kind};
use parking_lot::{Mutex, RwLock};

use configinator::{
    ActionAccessAuthOps, ActionAccessModelOps, ActionAccessPermission, ActionConfig,
    ContentDefinition, ModelConfig,
};

use stewball::{ArtifactKind, RefDepth, Storage};
use tracing::instrument;
use wasi_common::{
    sync::{add_to_linker, WasiCtxBuilder},
    WasiCtx,
};
use wasmtime::{
    AsContext, AsContextMut, Caller, Extern, Linker, Memory, MemoryType, Module, Store,
};

pub use wasmtime::Engine;

#[inline]
fn read_wasm_mem(
    caller: &mut Caller<'_, WasiCtx>,
    ptr: i32,
    buf: &mut [u8],
) -> Result<(), Box<dyn Error>> {
    let Some(Extern::Memory(mem)) = caller.get_export("memory") else {
        return Err("no mem".into());
    };

    mem.read(caller.as_context_mut(), ptr as usize, buf)?;
    Ok(())
}

#[inline]
fn write_wasm_mem(caller: &mut Caller<'_, WasiCtx>, bytes: &[u8]) -> Option<i64> {
    let alloc = match caller.get_export("alloc") {
        Some(Extern::Func(malloc)) => match malloc.typed::<i32, i32>(caller.as_context()) {
            Ok(malloc) => malloc,
            Err(_) => return None,
        },
        _ => return None,
    };

    let len = bytes.len();

    let Ok(params) = i32::try_from(len) else {
        return None;
    };

    let Ok(ptr) = alloc.call(caller.as_context_mut(), params) else {
        return None;
    };

    let Some(Extern::Memory(mem)) = caller.get_export("memory") else {
        return None;
    };

    match mem.write(caller.as_context_mut(), ptr as usize, bytes) {
        Ok(()) => {}
        Err(_) => return None,
    }

    let ptr64 = i64::from(ptr) << 32;
    let Ok(len64) = i64::try_from(len) else {
        return None;
    };

    Some(ptr64 | len64)
}

enum TxCall {
    Insert(u8, Bytes),
    Update(u8, [u8; 16], Bytes),
    Delete(u8, [u8; 16]),
    Get(u8, u8, Bytes, RefDepth),
    Query(u8, u8, u8, Bytes, RefDepth),
    Search(u8, u8, Bytes, RefDepth),
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Clone)]
pub struct Action {
    pub idx: u8,
    pub config: ActionConfig,

    module: Arc<RwLock<Option<Module>>>,
    engine: Engine,

    auth: Arc<Auth>,
    storage: Arc<Storage>,
    integrations: Arc<Vec<Integration>>,

    has_integrations: bool,
    allowed_integrations: Arc<HashMap<u8, Kind>>,
    has_actions: bool,
    allowed_actions: Arc<HashSet<u8>>,

    has_content_defs: bool,
    allowed_content_defs: Arc<HashSet<u8>>,

    #[allow(clippy::type_complexity)]
    allowed_model_ops: Arc<HashMap<u8, (Vec<ActionAccessModelOps>, Vec<Field>)>>,

    can_auth_set_token_fields: bool,

    can_model_insert: bool,
    can_model_update: bool,
    can_model_delete: bool,

    can_model_get: bool,
    can_model_query: bool,
    can_model_search: bool,
}

impl Action {
    #[instrument(
        skip(
            src,
            engine,
            config,
            auth,
            storage,
            integrations,
            model_map,
            content_map,
            action_configs
        ),
        fields(i, nm),
        err
    )]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        src: Option<Bytes>,
        engine: Engine,
        config: ActionConfig,
        auth: Arc<Auth>,
        storage: Arc<Storage>,
        integrations: Arc<Vec<Integration>>,
        model_map: &BTreeMap<String, &ModelConfig>,
        content_map: &BTreeMap<String, &ContentDefinition>,
        action_configs: &Option<Vec<ActionConfig>>,
    ) -> Result<Self, Box<dyn Error>> {
        tracing::Span::current().record("i", config.idx);
        tracing::Span::current().record("nm", &config.name);

        let module = if let Some(src) = src {
            Arc::new(RwLock::new(Some(unsafe {
                Module::deserialize(&engine, src)
            }?)))
        } else {
            Arc::new(RwLock::new(None))
        };

        let mut has_integrations = false;
        let mut allowed_integrations = HashMap::new();

        let mut has_actions = false;
        let mut allowed_actions = HashSet::new();

        let mut has_content_defs = false;
        let mut allowed_content_defs = HashSet::new();

        let mut allowed_model_ops = HashMap::new();

        let mut can_auth_set_token_fields = false;

        let mut can_model_insert = false;
        let mut can_model_update = false;
        let mut can_model_delete = false;

        let mut can_model_get = false;
        let mut can_model_query = false;
        let mut can_model_search = false;

        for access in &config.access {
            match access {
                ActionAccessPermission::Auth { ops } => {
                    for op in ops {
                        match op {
                            ActionAccessAuthOps::SetTokenFields => {
                                can_auth_set_token_fields = true;
                            }
                        }
                    }
                }
                ActionAccessPermission::Integration { name } => {
                    has_integrations = true;

                    for integration in integrations.iter() {
                        if integration.config.name == *name {
                            allowed_integrations
                                .insert(integration.config.idx, integration.config.send.clone());
                        }
                    }
                }
                ActionAccessPermission::Model { name, ops } => {
                    if let Some(model_config) = model_map.get(name)
                        && model_config.name == *name
                    {
                        for op in ops {
                            match op {
                                ActionAccessModelOps::Insert => can_model_insert = true,
                                ActionAccessModelOps::Update => can_model_update = true,
                                ActionAccessModelOps::Delete => can_model_delete = true,

                                ActionAccessModelOps::Get => can_model_get = true,
                                ActionAccessModelOps::Query => can_model_query = true,
                                ActionAccessModelOps::Search => can_model_search = true,
                            }
                        }

                        let mut fields = model_config.fields.clone();
                        fields.push(Field {
                            idx: 0,
                            name: "uuid".into(),
                            kind: Kind::Uuid,
                            indexed: Some(true),
                            queryable: None,
                            searchable: None,
                            mapping: None,
                            doc: None,
                            encrypted: None,
                            compressed: None,
                        });
                        fields.sort_by(|a, b| a.idx.cmp(&b.idx));

                        allowed_model_ops.insert(model_config.idx, (ops.clone(), fields));
                    }
                }
                ActionAccessPermission::Content { name } => {
                    has_content_defs = true;

                    if let Some(def) = content_map.get(name) {
                        allowed_content_defs.insert(def.idx);
                    }
                }
                ActionAccessPermission::Action { name } => {
                    has_actions = true;

                    if let Some(action_configs) = &action_configs {
                        for action in action_configs {
                            if action.name == *name {
                                allowed_actions.insert(action.idx);
                            }
                        }
                    }
                }
            }
        }

        Ok(Self {
            idx: config.idx,
            config,

            module,
            engine,

            auth,
            storage,
            integrations,

            has_actions,
            allowed_actions: Arc::new(allowed_actions),

            has_integrations,
            allowed_integrations: Arc::new(allowed_integrations),

            has_content_defs,
            allowed_content_defs: Arc::new(allowed_content_defs),

            allowed_model_ops: Arc::new(allowed_model_ops),

            can_auth_set_token_fields,

            can_model_insert,
            can_model_update,
            can_model_delete,

            can_model_get,
            can_model_query,
            can_model_search,
        })
    }

    #[instrument(skip(self, src), err)]
    pub fn set_wasm(&self, src: &[u8]) -> Result<(), Box<dyn Error>> {
        // todo: handle the case where precompiled modules are broken across versions
        // todo: of `wasmtime`.
        let compiled = self.engine.precompile_module(src)?;
        self.storage
            .put_artifact(self.idx, ArtifactKind::Action, &compiled)?;

        let mut module = self.module.write();
        *module = Some(unsafe { Module::deserialize(&self.engine, compiled) }?);

        Ok(())
    }

    #[instrument(skip(self, args, actions), err)]
    pub fn call(&self, args: &[u8], actions: &Arc<Vec<Action>>) -> Result<Bytes, Box<dyn Error>> {
        let mut linker = Linker::new(&self.engine);
        add_to_linker(&mut linker, |s| s)?;

        let wasi = WasiCtxBuilder::new().build();

        let mut store = Store::new(&self.engine, wasi);

        let memory_ty = MemoryType::new(1, None);
        Memory::new(&mut store, memory_ty)?;

        let args = args.to_vec();

        let trace_span = tracing::info_span!("trace");

        let auth_span = if self.can_auth_set_token_fields {
            Some(tracing::info_span!("auth"))
        } else {
            None
        };
        let storage_span = if self.can_model_delete
            || self.can_model_get
            || self.can_model_insert
            || self.can_model_query
            || self.can_model_search
            || self.can_model_update
            || self.has_content_defs
        {
            Some(tracing::info_span!("storage"))
        } else {
            None
        };
        let integration_span = if self.has_integrations {
            Some(tracing::info_span!("integration"))
        } else {
            None
        };
        let action_span = if self.has_actions {
            Some(tracing::info_span!("action"))
        } else {
            None
        };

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

        let out = Arc::new(Mutex::new(None));
        let out_clone = Arc::clone(&out);

        linker.func_wrap(
            "env",
            "host_set_output",
            move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i32 {
                let mut buf = BytesMut::zeroed(len as usize);

                if read_wasm_mem(&mut caller, ptr, &mut buf).is_ok() {
                    let mut out = out_clone.lock();
                    *out = Some(buf.into());

                    return 1;
                }

                0
            },
        )?;

        linker.func_wrap(
            "env",
            "host_trace",
            move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i32 {
                let mut payload = BytesMut::zeroed(len as usize);

                if read_wasm_mem(&mut caller, ptr, &mut payload).is_ok() {
                    match flexbuffers::Reader::get_root(&payload[..]) {
                        Ok(root) => {
                            return trace_span.in_scope(|| {
                                let level = root.as_vector().idx(0).as_u8();
                                let content = root.as_vector().idx(1).as_str();

                                match level {
                                    0 => tracing::trace!("{:?}", content),
                                    1 => tracing::debug!("{:?}", content),
                                    2 => tracing::info!("{:?}", content),
                                    3 => tracing::warn!("{:?}", content),
                                    4 => tracing::error!("{:?}", content),
                                    _ => (),
                                }

                                1
                            });
                        }
                        Err(err) => tracing::error!(%err),
                    }
                }

                0
            },
        )?;

        if self.can_auth_set_token_fields {
            let auth = self.auth.clone();
            let auth_span = auth_span.expect("span not declared");

            linker.func_wrap(
                "env",
                "host_auth_set_claims",
                move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i32 {
                    let mut payload = BytesMut::zeroed(len as usize);

                    if read_wasm_mem(&mut caller, ptr, &mut payload).is_ok() {
                        match flexbuffers::Reader::get_root(&payload[..]) {
                            Ok(root) => {
                                let account = root.as_vector().idx(0).as_str().as_bytes();
                                let src_claims = root.as_vector().idx(1).as_vector();

                                let mut builder = flexbuffers::Builder::new(
                                    &flexbuffers::BuilderOptions::SHARE_NONE,
                                );
                                let mut claims_builder = builder.start_vector();
                                let system_claims_gap = claims_builder.start_vector();
                                system_claims_gap.end_vector();

                                for claim in &auth.config.access_token.claims {
                                    if let Err(err) = claim.kind.copy_to(
                                        &src_claims.idx(claim.idx as usize - 1),
                                        &mut claims_builder,
                                    ) {
                                        tracing::error!(%err);
                                        return 0;
                                    }
                                }

                                claims_builder.end_vector();

                                return auth_span.in_scope(|| {
                                    match auth.set_claims(account, builder.view()) {
                                        Ok(()) => 1,
                                        Err(err) => {
                                            tracing::error!(%err);
                                            0
                                        }
                                    }
                                });
                            }
                            Err(err) => tracing::error!(%err),
                        }
                    }

                    0
                },
            )?;
        }

        if self.has_content_defs {
            let storage = self.storage.clone();
            let allowed_content_defs = self.allowed_content_defs.clone();
            let storage_span_clone = storage_span.clone().expect("span not declared");

            linker.func_wrap(
                "env",
                "host_content_get",
                move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i64 {
                    let mut payload = BytesMut::zeroed(len as usize);

                    if read_wasm_mem(&mut caller, ptr, &mut payload).is_ok() {
                        match flexbuffers::Reader::get_root(&payload[..]) {
                            Ok(root) => {
                                let root_vec = root.as_vector();

                                let def_idx = root_vec.idx(0).as_u8();

                                if allowed_content_defs.contains(&def_idx) {
                                    let mut key_or_idx_value = BytesMut::new();

                                    for byte in &root_vec.idx(1).as_vector() {
                                        key_or_idx_value.put_u8(byte.as_u8());
                                    }

                                    let field_idx = root_vec.idx(2).as_u8();

                                    return storage_span_clone.in_scope(|| {
                                        if let Ok(val) = storage.get_content(
                                            def_idx,
                                            field_idx,
                                            &key_or_idx_value[..],
                                        ) && let Some(res) = write_wasm_mem(&mut caller, &val)
                                        {
                                            return res;
                                        }

                                        0
                                    });
                                }
                            }
                            Err(err) => tracing::error!(%err),
                        }
                    }

                    0
                },
            )?;

            let storage = self.storage.clone();
            let allowed_content_defs = self.allowed_content_defs.clone();
            let storage_span_clone = storage_span.clone().expect("span not declared");

            linker.func_wrap(
                "env",
                "host_content_list",
                move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i64 {
                    let mut payload = BytesMut::zeroed(len as usize);

                    if read_wasm_mem(&mut caller, ptr, &mut payload).is_ok() {
                        match flexbuffers::Reader::get_root(&payload[..]) {
                            Ok(root) => {
                                let def_idx = root.as_vector().idx(0).as_u8();

                                if allowed_content_defs.contains(&def_idx) {
                                    return storage_span_clone.in_scope(|| {
                                        if let Ok(val) = storage.list_content(def_idx)
                                            && let Some(res) = write_wasm_mem(&mut caller, &val)
                                        {
                                            return res;
                                        }
                                        0
                                    });
                                }
                            }
                            Err(err) => tracing::error!(%err),
                        }
                    }

                    0
                },
            )?;

            let storage = self.storage.clone();
            let allowed_content_defs = self.allowed_content_defs.clone();
            let storage_span_clone = storage_span.clone().expect("span not declared");

            linker.func_wrap(
                "env",
                "host_content_search",
                move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i64 {
                    let mut payload = BytesMut::zeroed(len as usize);

                    if read_wasm_mem(&mut caller, ptr, &mut payload).is_ok() {
                        match flexbuffers::Reader::get_root(&payload[..]) {
                            Ok(root) => {
                                let root_vec = root.as_vector();

                                let def_idx = root_vec.idx(0).as_u8();
                                let field_idx = root_vec.idx(1).as_u8();

                                if allowed_content_defs.contains(&def_idx) {
                                    let mut value = BytesMut::new();

                                    for byte in &root_vec.idx(2).as_vector() {
                                        value.put_u8(byte.as_u8());
                                    }

                                    return storage_span_clone.in_scope(|| {
                                        if let Ok(val) =
                                            storage.search_content(def_idx, field_idx, &value[..])
                                            && let Some(res) = write_wasm_mem(&mut caller, &val)
                                        {
                                            return res;
                                        }

                                        0
                                    });
                                }
                            }
                            Err(err) => tracing::error!(%err),
                        }
                    }

                    0
                },
            )?;
        }

        let call_tx = if self.config.transactional == Some(true) {
            let (tx, rx) = std::sync::mpsc::channel::<(TxCall, oneshot::Sender<Option<Bytes>>)>();
            let storage = self.storage.clone();

            let txn_span = storage_span
                .clone()
                .expect("span not declared")
                .in_scope(|| tracing::info_span!("txn"));

            std::thread::spawn(move || {
                txn_span.in_scope(|| match storage.write_txn() {
                    Ok(mut txn) => {
                        while let Ok((call, send)) = rx.recv() {
                            if let Ok(child_txn) = txn.child_tx() {
                                let result = match call {
                                    TxCall::Insert(idx, payload) => {
                                        if let Ok(res) =
                                            storage.insert_model(idx, &payload[..], Some(child_txn))
                                        {
                                            send.send(Some(Bytes::copy_from_slice(&res[..])))
                                        } else {
                                            send.send(None)
                                        }
                                    }
                                    TxCall::Update(idx, uuid, payload) => {
                                        if let Ok(()) = storage.update_model(
                                            idx,
                                            uuid,
                                            &payload[..],
                                            Some(child_txn),
                                        ) {
                                            send.send(Some(Bytes::new()))
                                        } else {
                                            send.send(None)
                                        }
                                    }
                                    TxCall::Delete(idx, payload) => {
                                        if let Ok(()) =
                                            storage.delete_model(idx, payload, Some(child_txn))
                                        {
                                            send.send(Some(Bytes::new()))
                                        } else {
                                            send.send(None)
                                        }
                                    }
                                    TxCall::Get(model, field, payload, ref_depth) => {
                                        if let Ok(res) = storage.get_model(
                                            model,
                                            field,
                                            &payload[..],
                                            &ref_depth,
                                            Some(child_txn),
                                        ) {
                                            send.send(Some(res))
                                        } else {
                                            send.send(None)
                                        }
                                    }
                                    TxCall::Query(model, field, expression, payload, ref_depth) => {
                                        if let Ok(res) = storage.query_model(
                                            model,
                                            field,
                                            expression,
                                            &payload[..],
                                            &ref_depth,
                                            Some(child_txn),
                                        ) {
                                            send.send(Some(res))
                                        } else {
                                            send.send(None)
                                        }
                                    }
                                    TxCall::Search(model, field, payload, ref_depth) => {
                                        if let Ok(res) = storage.search_model(
                                            model,
                                            field,
                                            &payload[..],
                                            &ref_depth,
                                            Some(child_txn),
                                        ) {
                                            send.send(Some(res))
                                        } else {
                                            send.send(None)
                                        }
                                    }
                                };

                                if let Err(err) = result {
                                    tracing::error!(%err);
                                }
                            }
                        }

                        if let Err(err) = txn.commit() {
                            tracing::error!(%err);
                        }
                    }
                    Err(err) => {
                        tracing::error!(%err);
                    }
                });
            });

            Arc::new(Some(tx))
        } else {
            Arc::new(None)
        };

        if self.can_model_insert {
            let storage = self.storage.clone();
            let allowed_model_ops = self.allowed_model_ops.clone();
            let call_tx = call_tx.clone();
            let storage_span_clone = storage_span.clone().expect("span not declared");

            linker.func_wrap(
                "env",
                "host_model_insert",
                move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i64 {
                    let mut payload = BytesMut::zeroed(len as usize);

                    if read_wasm_mem(&mut caller, ptr, &mut payload).is_ok() {
                        match flexbuffers::Reader::get_root(&payload[..]) {
                            Ok(root) => {
                                let root_vec = root.as_vector();

                                let model_idx = root_vec.idx(0).as_u8();

                                if let Some((ops, fields)) = allowed_model_ops.get(&model_idx) {
                                    for op in ops {
                                        if let ActionAccessModelOps::Insert = op {
                                            let payload = root_vec.idx(1).as_vector();

                                            let mut builder = flexbuffers::Builder::new(
                                                &flexbuffers::BuilderOptions::SHARE_NONE,
                                            );
                                            let mut item = builder.start_vector();

                                            for field in fields {
                                                if field.idx != 0
                                                    && let Err(err) = field.kind.copy_to(
                                                        &payload.idx(field.idx as usize - 1),
                                                        &mut item,
                                                    )
                                                {
                                                    tracing::error!(%err);
                                                    return 0;
                                                }
                                            }

                                            item.end_vector();

                                            return storage_span_clone.in_scope(|| {
                                                if let Some(call_tx) = &*call_tx {
                                                    let (tx, rx) = oneshot::channel();

                                                    if let Err(err) = call_tx.send((
                                                        TxCall::Insert(
                                                            model_idx,
                                                            Bytes::copy_from_slice(builder.view()),
                                                        ),
                                                        tx,
                                                    )) {
                                                        tracing::error!(%err);
                                                    }

                                                    match rx.recv() {
                                                        Ok(val) => match val {
                                                            Some(val) => {
                                                                if let Some(res) = write_wasm_mem(
                                                                    &mut caller,
                                                                    &val[0..16],
                                                                ) {
                                                                    return res;
                                                                }
                                                            }
                                                            None => {
                                                                return 0;
                                                            }
                                                        },
                                                        Err(err) => tracing::error!(%err),
                                                    }
                                                } else {
                                                    match storage.insert_model(
                                                        model_idx,
                                                        builder.view(),
                                                        None,
                                                    ) {
                                                        Ok(val) => {
                                                            if let Some(res) =
                                                                write_wasm_mem(&mut caller, &val)
                                                            {
                                                                return res;
                                                            }
                                                        }
                                                        Err(err) => tracing::error!(%err),
                                                    }
                                                }

                                                0
                                            });
                                        }
                                    }
                                }
                            }
                            Err(err) => tracing::error!(%err),
                        }
                    }

                    0
                },
            )?;
        }

        if self.can_model_update {
            let storage = self.storage.clone();
            let allowed_model_ops = self.allowed_model_ops.clone();
            let call_tx = call_tx.clone();
            let storage_span_clone = storage_span.clone().expect("span not declared");

            linker.func_wrap(
                "env",
                "host_model_update",
                move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i32 {
                    let mut payload = BytesMut::zeroed(len as usize);

                    if read_wasm_mem(&mut caller, ptr, &mut payload).is_ok() {
                        match flexbuffers::Reader::get_root(&payload[..]) {
                            Ok(root) => {
                                let root_vec = root.as_vector();

                                let model_idx = root_vec.idx(0).as_u8();

                                if let Some((ops, fields)) = allowed_model_ops.get(&model_idx) {
                                    for op in ops {
                                        if let ActionAccessModelOps::Update = op {
                                            let payload = root_vec.idx(1).as_vector();

                                            let mut builder = flexbuffers::Builder::new(
                                                &flexbuffers::BuilderOptions::SHARE_NONE,
                                            );
                                            let mut item = builder.start_vector();

                                            for field in fields {
                                                if field.idx != 0
                                                    && let Err(err) = field.kind.copy_to(
                                                        &payload.idx(field.idx as usize - 1),
                                                        &mut item,
                                                    )
                                                {
                                                    tracing::error!(%err);
                                                    return 0;
                                                }
                                            }

                                            item.end_vector();

                                            let uuid = root_vec.idx(1).as_vector().iter().fold(
                                                [0u8; 16],
                                                |mut acc, v| {
                                                    let pos = acc[15];

                                                    if pos == 15 {
                                                        acc[15] = v.as_u8();
                                                    } else {
                                                        acc[pos as usize] = v.as_u8();
                                                        acc[15] += 1;
                                                    }

                                                    acc
                                                },
                                            );

                                            return storage_span_clone.in_scope(|| {
                                                if let Some(call_tx) = &*call_tx {
                                                    let (tx, rx) = oneshot::channel();

                                                    if let Err(err) = call_tx.send((
                                                        TxCall::Update(
                                                            model_idx,
                                                            uuid,
                                                            Bytes::copy_from_slice(builder.view()),
                                                        ),
                                                        tx,
                                                    )) {
                                                        tracing::error!(%err);
                                                    }

                                                    match rx.recv() {
                                                        Ok(_) => {
                                                            return 1;
                                                        }
                                                        Err(err) => tracing::error!(%err),
                                                    }
                                                } else {
                                                    match storage.update_model(
                                                        model_idx,
                                                        uuid,
                                                        builder.view(),
                                                        None,
                                                    ) {
                                                        Ok(()) => {
                                                            return 1;
                                                        }
                                                        Err(err) => tracing::error!(%err),
                                                    }
                                                }
                                                0
                                            });
                                        }
                                    }
                                }
                            }
                            Err(err) => tracing::error!(%err),
                        }
                    }

                    0
                },
            )?;
        }

        if self.can_model_delete {
            let storage = self.storage.clone();
            let allowed_model_ops = self.allowed_model_ops.clone();
            let call_tx = call_tx.clone();
            let storage_span_clone = storage_span.clone().expect("span not declared");

            linker.func_wrap(
                "env",
                "host_model_delete",
                move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i32 {
                    let mut payload = BytesMut::zeroed(len as usize);

                    if read_wasm_mem(&mut caller, ptr, &mut payload).is_ok() {
                        match flexbuffers::Reader::get_root(&payload[..]) {
                            Ok(root) => {
                                let root_vec = root.as_vector();

                                let model_idx = root_vec.idx(0).as_u8();

                                if let Some((ops, _)) = allowed_model_ops.get(&model_idx) {
                                    for op in ops {
                                        if let ActionAccessModelOps::Delete = op {
                                            let uuid = root_vec.idx(1).as_vector().iter().fold(
                                                [0u8; 16],
                                                |mut acc, v| {
                                                    let pos = acc[15];

                                                    if pos == 15 {
                                                        acc[15] = v.as_u8();
                                                    } else {
                                                        acc[pos as usize] = v.as_u8();
                                                        acc[15] += 1;
                                                    }

                                                    acc
                                                },
                                            );

                                            return storage_span_clone.in_scope(|| {
                                                if let Some(call_tx) = &*call_tx {
                                                    let (tx, rx) = oneshot::channel();

                                                    if let Err(err) = call_tx
                                                        .send((TxCall::Delete(model_idx, uuid), tx))
                                                    {
                                                        tracing::error!(%err);
                                                    }

                                                    match rx.recv() {
                                                        Ok(_) => {
                                                            return 1;
                                                        }
                                                        Err(err) => tracing::error!(%err),
                                                    }
                                                } else {
                                                    match storage
                                                        .delete_model(model_idx, uuid, None)
                                                    {
                                                        Ok(()) => {
                                                            return 1;
                                                        }
                                                        Err(err) => tracing::error!(%err),
                                                    }
                                                }
                                                0
                                            });
                                        }
                                    }
                                }
                            }
                            Err(err) => tracing::error!(%err),
                        }
                    }

                    0
                },
            )?;
        }

        if self.can_model_get {
            let storage = self.storage.clone();
            let allowed_model_ops = self.allowed_model_ops.clone();
            let call_tx = call_tx.clone();
            let storage_span_clone = storage_span.clone().expect("span not declared");

            linker.func_wrap(
                "env",
                "host_model_get",
                move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i64 {
                    let mut payload = BytesMut::zeroed(len as usize);

                    if read_wasm_mem(&mut caller, ptr, &mut payload).is_ok() {
                        match flexbuffers::Reader::get_root(&payload[..]) {
                            Ok(root) => {
                                let root_vec = root.as_vector();

                                let model_idx = root_vec.idx(0).as_u8();

                                if let Some((ops, fields)) = allowed_model_ops.get(&model_idx) {
                                    for op in ops {
                                        if let ActionAccessModelOps::Get = op {
                                            let field_idx = root_vec.idx(1).as_u8();

                                            if let Some(idx_f) = fields.get(field_idx as usize) {
                                                if idx_f.indexed != Some(true) {
                                                    tracing::error!(
                                                        i = field_idx,
                                                        "field is not indexed"
                                                    );
                                                    return 0;
                                                }
                                            } else {
                                                tracing::error!(
                                                    i = field_idx,
                                                    "field out of range"
                                                );
                                                return 0;
                                            }

                                            let mut key_or_idx_value = BytesMut::new();

                                            for byte in &root_vec.idx(2).as_vector() {
                                                key_or_idx_value.put_u8(byte.as_u8());
                                            }

                                            return storage_span_clone.in_scope(|| {
                                                if let Some(call_tx) = &*call_tx {
                                                    let (tx, rx) = oneshot::channel();

                                                    if let Err(err) = call_tx.send((
                                                        TxCall::Get(
                                                            model_idx,
                                                            field_idx,
                                                            key_or_idx_value.into(),
                                                            RefDepth(vec![]), // todo
                                                        ),
                                                        tx,
                                                    )) {
                                                        tracing::error!(%err);
                                                    }

                                                    match rx.recv() {
                                                        Ok(val) => match val {
                                                            Some(val) => {
                                                                if let Some(res) = write_wasm_mem(
                                                                    &mut caller,
                                                                    &val,
                                                                ) {
                                                                    return res;
                                                                }
                                                            }
                                                            None => {
                                                                return 0;
                                                            }
                                                        },
                                                        Err(err) => tracing::error!(%err),
                                                    }
                                                } else {
                                                    match storage.get_model(
                                                        model_idx,
                                                        field_idx,
                                                        &key_or_idx_value[..],
                                                        &RefDepth(vec![]), // todo
                                                        None,
                                                    ) {
                                                        Ok(val) => {
                                                            if let Some(res) =
                                                                write_wasm_mem(&mut caller, &val)
                                                            {
                                                                return res;
                                                            }
                                                        }
                                                        Err(err) => tracing::error!(%err),
                                                    }
                                                }
                                                0
                                            });
                                        }
                                    }
                                }
                            }
                            Err(err) => tracing::error!(%err),
                        }
                    }

                    0
                },
            )?;
        }

        if self.can_model_query {
            let storage = self.storage.clone();
            let allowed_model_ops = self.allowed_model_ops.clone();
            let call_tx = call_tx.clone();
            let storage_span_clone = storage_span.clone().expect("span not declared");

            linker.func_wrap(
                "env",
                "host_model_query",
                move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i64 {
                    let mut payload = BytesMut::zeroed(len as usize);

                    if read_wasm_mem(&mut caller, ptr, &mut payload).is_ok() {
                        match flexbuffers::Reader::get_root(&payload[..]) {
                            Ok(root) => {
                                let root_vec = root.as_vector();

                                let model_idx = root_vec.idx(0).as_u8();

                                if let Some((ops, fields)) = allowed_model_ops.get(&model_idx) {
                                    for op in ops {
                                        if let ActionAccessModelOps::Query = op {
                                            let queryable_field = root_vec.idx(1).as_u8();

                                            if let Some(qf) = fields.get(queryable_field as usize) {
                                                if qf.queryable != Some(true) {
                                                    tracing::error!(
                                                        i = queryable_field,
                                                        "field is not queryable"
                                                    );
                                                    return 0;
                                                }
                                            } else {
                                                tracing::error!(
                                                    i = queryable_field,
                                                    "field out of range"
                                                );
                                                return 0;
                                            }

                                            let expression = root_vec.idx(2).as_u8();

                                            let mut value = BytesMut::new();

                                            for byte in &root_vec.idx(3).as_vector() {
                                                value.put_u8(byte.as_u8());
                                            }

                                            return storage_span_clone.in_scope(|| {
                                                if let Some(call_tx) = &*call_tx {
                                                    let (tx, rx) = oneshot::channel();

                                                    if let Err(err) = call_tx.send((
                                                        TxCall::Query(
                                                            model_idx,
                                                            queryable_field,
                                                            expression,
                                                            value.into(),
                                                            RefDepth(vec![]), // todo
                                                        ),
                                                        tx,
                                                    )) {
                                                        tracing::error!(%err);
                                                    }

                                                    match rx.recv() {
                                                        Ok(val) => match val {
                                                            Some(val) => {
                                                                if let Some(res) = write_wasm_mem(
                                                                    &mut caller,
                                                                    &val,
                                                                ) {
                                                                    return res;
                                                                }
                                                            }
                                                            None => {
                                                                return 0;
                                                            }
                                                        },
                                                        Err(err) => tracing::error!(%err),
                                                    }
                                                } else {
                                                    match storage.query_model(
                                                        model_idx,
                                                        queryable_field,
                                                        expression,
                                                        &value[..],
                                                        &RefDepth(vec![]), // todo
                                                        None,
                                                    ) {
                                                        Ok(val) => {
                                                            if let Some(res) =
                                                                write_wasm_mem(&mut caller, &val)
                                                            {
                                                                return res;
                                                            }
                                                        }
                                                        Err(err) => tracing::error!(%err),
                                                    }
                                                }
                                                0
                                            });
                                        }
                                    }
                                }
                            }
                            Err(err) => tracing::error!(%err),
                        }
                    }

                    0
                },
            )?;
        }

        if self.can_model_search {
            let storage = self.storage.clone();
            let allowed_model_ops = self.allowed_model_ops.clone();
            let storage_span_clone = storage_span.clone().expect("span not declared");

            linker.func_wrap(
                "env",
                "host_model_search",
                move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i64 {
                    let mut payload = BytesMut::zeroed(len as usize);

                    if read_wasm_mem(&mut caller, ptr, &mut payload).is_ok() {
                        match flexbuffers::Reader::get_root(&payload[..]) {
                            Ok(root) => {
                                let root_vec = root.as_vector();
                                let model_idx = root_vec.idx(0).as_u8();

                                if let Some((ops, fields)) = allowed_model_ops.get(&model_idx) {
                                    for op in ops {
                                        if let ActionAccessModelOps::Search = op {
                                            let searchable_field = root_vec.idx(1).as_u8();

                                            if let Some(sf) = fields.get(searchable_field as usize)
                                            {
                                                if sf.searchable != Some(true) {
                                                    tracing::error!(
                                                        i = searchable_field,
                                                        "field is not searchable"
                                                    );
                                                    return 0;
                                                }
                                            } else {
                                                tracing::error!(
                                                    i = searchable_field,
                                                    "field out of range"
                                                );
                                                return 0;
                                            }

                                            let mut value = BytesMut::new();

                                            for byte in &root_vec.idx(2).as_vector() {
                                                value.put_u8(byte.as_u8());
                                            }

                                            return storage_span_clone.in_scope(|| {
                                                if let Some(call_tx) = &*call_tx {
                                                    let (tx, rx) = oneshot::channel();

                                                    if let Err(err) = call_tx.send((
                                                        TxCall::Search(
                                                            model_idx,
                                                            searchable_field,
                                                            value.into(),
                                                            RefDepth(vec![]), // todo
                                                        ),
                                                        tx,
                                                    )) {
                                                        tracing::error!(%err);
                                                    }

                                                    match rx.recv() {
                                                        Ok(val) => match val {
                                                            Some(val) => {
                                                                if let Some(res) = write_wasm_mem(
                                                                    &mut caller,
                                                                    &val,
                                                                ) {
                                                                    return res;
                                                                }
                                                            }
                                                            None => {
                                                                return 0;
                                                            }
                                                        },
                                                        Err(err) => tracing::error!(%err),
                                                    }
                                                } else {
                                                    match storage.search_model(
                                                        model_idx,
                                                        searchable_field,
                                                        &value[..],
                                                        &RefDepth(vec![]), // todo
                                                        None,
                                                    ) {
                                                        Ok(val) => {
                                                            if let Some(res) =
                                                                write_wasm_mem(&mut caller, &val)
                                                            {
                                                                return res;
                                                            }
                                                        }
                                                        Err(err) => tracing::error!(%err),
                                                    }
                                                }
                                                0
                                            });
                                        }
                                    }
                                }
                            }
                            Err(err) => tracing::error!(%err),
                        }
                    }

                    0
                },
            )?;
        }

        if self.has_integrations {
            let integrations = self.integrations.clone();
            let allowed_integrations = self.allowed_integrations.clone();
            let integration_span = integration_span.expect("span not declared");

            linker.func_wrap(
                "env",
                "host_integration",
                move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i64 {
                    let mut payload = BytesMut::zeroed(len as usize);

                    if read_wasm_mem(&mut caller, ptr, &mut payload).is_ok() {
                        match flexbuffers::Reader::get_root(&payload[..]) {
                            Ok(root) => {
                                let root_vec = root.as_vector();

                                let idx = root_vec.idx(0).as_u8();

                                if let Some(send_kind) = allowed_integrations.get(&idx) {
                                    if let Some(integration) = integrations.get(idx as usize) {
                                        let payload = root_vec.idx(1);

                                        let mut builder = flexbuffers::Builder::new(
                                            &flexbuffers::BuilderOptions::SHARE_NONE,
                                        );
                                        let mut item = builder.start_vector();

                                        if let Err(err) = send_kind.copy_to(&payload, &mut item) {
                                            tracing::error!(%err);
                                            return 0;
                                        }

                                        item.end_vector();

                                        return integration_span.in_scope(|| {
                                            match integration.invoke(builder.view()) {
                                                Ok(val) => {
                                                    if let Some(res) =
                                                        write_wasm_mem(&mut caller, &val[..])
                                                    {
                                                        return res;
                                                    }
                                                }
                                                Err(err) => tracing::error!(%err),
                                            }

                                            0
                                        });
                                    }
                                    tracing::error!("no integration at index {}", idx);
                                } else {
                                    tracing::error!(
                                        "attempted to access integration not in perms."
                                    );
                                }
                            }
                            Err(err) => tracing::error!(%err),
                        }
                    }

                    0
                },
            )?;
        }

        if self.has_actions {
            let actions = actions.clone();
            let allowed_actions = self.allowed_actions.clone();
            let action_span = action_span.expect("span not declared");

            linker.func_wrap(
                "env",
                "host_action",
                move |mut caller: Caller<'_, WasiCtx>, ptr: i32, len: i32| -> i64 {
                    let mut payload = BytesMut::zeroed(len as usize);

                    if read_wasm_mem(&mut caller, ptr, &mut payload).is_ok() {
                        match flexbuffers::Reader::get_root(&payload[..]) {
                            Ok(root) => {
                                let root_vec = root.as_vector();

                                let idx = root_vec.idx(0).as_u8();

                                if allowed_actions.contains(&idx) {
                                    if let Some(action) = actions.get(idx as usize) {
                                        let payload = root_vec.idx(1);

                                        let mut builder = flexbuffers::Builder::new(
                                            &flexbuffers::BuilderOptions::SHARE_NONE,
                                        );
                                        let mut accepts = builder.start_vector();

                                        if let Err(err) =
                                            action.config.accepts.copy_to(&payload, &mut accepts)
                                        {
                                            tracing::error!(%err);
                                            return 0;
                                        }

                                        accepts.end_vector();

                                        return action_span.in_scope(|| {
                                            match action.call(builder.view(), &actions) {
                                                Ok(val) => {
                                                    if let Some(res) =
                                                        write_wasm_mem(&mut caller, &val)
                                                    {
                                                        return res;
                                                    }
                                                }
                                                Err(err) => tracing::error!(%err),
                                            }
                                            0
                                        });
                                    }
                                    tracing::error!("action does not exist at index {}", &idx);
                                } else {
                                    tracing::error!(
                                        "attempted to access action at index {} not in perms",
                                        &idx
                                    );
                                }
                            }
                            Err(err) => tracing::error!(%err),
                        }
                    }

                    0
                },
            )?;
        }

        if let Some(module) = &*self.module.read() {
            linker.module(&mut store, "", module)?;
        }

        if linker
            .get_default(&mut store, "")?
            .typed::<(), ()>(&store)?
            .call(&mut store, ())
            .is_err()
        {
            return Err("wasm call failed".into());
        }

        let out = out.lock();
        Ok(out.clone().unwrap_or(Bytes::new()))
    }
}
