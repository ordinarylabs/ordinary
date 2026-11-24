#![doc = include_str!("../README.md")]
#![doc = include_str!("../docs/function-config-reference.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::missing_errors_doc, clippy::cast_sign_loss)]

// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

#[cfg(feature = "build")]
pub mod build;
#[cfg(feature = "modify")]
pub mod modify;
mod runtime;

pub use bytes::Bytes;
pub use hashbrown::HashMap;
pub use ordinary_auth::OrdinaryAuth;
pub use ordinary_config::{DatabaseModelConfig, FunctionConfig};
pub use ordinary_storage::OrdinaryStorage;
use std::collections::BTreeSet;
use std::net::IpAddr;
pub use wasmtime::Engine;

use anyhow::bail;
use hashbrown::HashSet;
use http::{HeaderMap, HeaderValue};
use ordinary_config::{
    FfiConfig, FfiSerialization, FfiVersion, FunctionAccessAuthOps, FunctionAccessDatabaseOps,
    FunctionAccessPermission, OrdinaryAppConfig,
};
use ordinary_storage::ArtifactKind;
use ordinary_types::{Field, Kind, flexbuffer_reader_to_json, json_to_flexbuffer_vec};
use std::sync::Arc;
use tracing::{Instrument, instrument};

use wasmtime::Store;
use wasmtime::component::Component;

use ordinary_extension::OrdinaryExtension;
use rustc_hash::FxHashMap;

pub enum RenderMode {
    Input(Option<Bytes>),
}

type HostV1 =
    Arc<tokio::sync::Mutex<Option<(Store<runtime::v1::ComponentRunStates>, runtime::v1::Host_)>>>;

// todo: consider nohash-hasher
type AllowedDatabaseModelOps = FxHashMap<u8, (HashSet<FunctionAccessDatabaseOps>, Kind, Kind)>;
// todo: consider nohash-hasher
type AllowedExtensionOps = HashMap<String, FxHashMap<u16, (Kind, Kind)>>;

#[expect(clippy::struct_excessive_bools)]
#[derive(Clone)]
pub struct OrdinaryFunction {
    host: Option<String>,
    app_config: Arc<OrdinaryAppConfig>,
    domain: String,

    pub name: String,
    pub ffi: FfiConfig,
    pub claims: Kind,
    pub input: Kind,
    pub output: Kind,
    pub readonly: bool,
    pub fn_config: FunctionConfig,

    pub secure: bool,
    pub reporting_endpoints: HeaderValue,

    engine: Engine,
    host_v1: HostV1,

    auth: Arc<OrdinaryAuth>,
    storage: Arc<OrdinaryStorage>,
    extensions: Arc<HashMap<String, OrdinaryExtension>>,

    /// idx -> (ops, fields, `read_one_kind`/`write_kind`, `read_many_kind`)
    allowed_model_ops: Arc<AllowedDatabaseModelOps>,
    /// name -> {idx -> (`input_kind`, `output_kind`)}
    allowed_extension_ops: Arc<AllowedExtensionOps>,

    can_auth_set_token_fields: bool,

    can_model_insert: bool,
    can_model_update: bool,
    can_model_delete: bool,

    can_model_get: bool,
    can_model_query: bool,
}

impl OrdinaryFunction {
    #[instrument(name = "fn" skip_all, fields(nm = tracing::field::display(fn_config.name_validated())), err)]
    #[expect(clippy::too_many_arguments, clippy::too_many_lines)]
    pub async fn new(
        app_config: Arc<OrdinaryAppConfig>,
        secure: bool,
        host: Option<&str>,

        src: Option<Bytes>,
        engine: Engine,
        fn_config: FunctionConfig,
        auth: Arc<OrdinaryAuth>,
        storage: Arc<OrdinaryStorage>,
        model_map: &HashMap<String, DatabaseModelConfig>,
        extensions: Arc<HashMap<String, OrdinaryExtension>>,
    ) -> anyhow::Result<Self> {
        let domain = app_config.domain(host)?;
        let ffi = fn_config.ffi_validated();

        let mut allowed_model_ops: AllowedDatabaseModelOps = FxHashMap::default();
        let mut allowed_extension_ops: AllowedExtensionOps = HashMap::new();

        let mut can_auth_set_token_fields = false;

        let mut can_model_insert = false;
        let mut can_model_update = false;
        let mut can_model_delete = false;

        let mut can_model_get = false;
        let mut can_model_query = false;

        if let Some(access) = &fn_config.access {
            for access in access {
                match access {
                    FunctionAccessPermission::Auth { ops } => {
                        for op in ops {
                            match op {
                                FunctionAccessAuthOps::SetClaims => {
                                    can_auth_set_token_fields = true;
                                }
                            }
                        }
                    }
                    FunctionAccessPermission::Database { model, ops } => {
                        if let Some(model_config) = model_map.get(model)
                            && model_config.name == *model
                        {
                            let ops = ops.iter().cloned().collect::<HashSet<_>>();

                            for op in &ops {
                                match op {
                                    FunctionAccessDatabaseOps::Insert => can_model_insert = true,
                                    FunctionAccessDatabaseOps::Update => can_model_update = true,
                                    FunctionAccessDatabaseOps::Delete => can_model_delete = true,

                                    FunctionAccessDatabaseOps::Get => can_model_get = true,
                                    FunctionAccessDatabaseOps::Query => can_model_query = true,
                                }
                            }

                            let mut fields = model_config.fields.clone();
                            fields.sort_by_key(|a| a.idx);

                            let one_kind = Kind::Object {
                                name: model.clone(),
                                fields: fields.clone(),
                            };
                            let many_kind = Kind::List {
                                kind: Box::new(one_kind.clone()),
                            };

                            if let Some(existing) = allowed_model_ops.get_mut(&model_config.idx) {
                                for op in &ops {
                                    existing.0.insert(op.clone());
                                }
                            } else {
                                allowed_model_ops
                                    .insert(model_config.idx, (ops, one_kind, many_kind));
                            }
                        } else {
                            bail!("model '{model}' does not exist");
                        }
                    }
                    FunctionAccessPermission::Extension { name, ops } => {
                        if let Some(extension) = extensions.get(name) {
                            let ops = ops.iter().cloned().collect::<BTreeSet<_>>();
                            let mut op_map = FxHashMap::default();

                            for op in &ops {
                                if let Some(id) = extension.operation_id_by_name(op)
                                    && let Some((input_kind, output_kind)) =
                                        extension.operation_io_by_name(op)
                                {
                                    op_map.insert(id, (input_kind, output_kind));
                                } else {
                                    bail!("operation '{op}' does not exist on extension '{name}");
                                }
                            }

                            if let Some(existing) = allowed_extension_ops.get_mut(name) {
                                for (k, (v1, v2)) in &op_map {
                                    existing.insert(*k, (v1.clone(), v2.clone()));
                                }
                            } else {
                                allowed_extension_ops.insert(name.clone(), op_map);
                            }
                        } else {
                            bail!(
                                "extension '{name}' does not exist or this application does not have access to it"
                            );
                        }
                    }
                }
            }
        }

        let allowed_model_ops = Arc::new(allowed_model_ops);
        let allowed_extension_ops = Arc::new(allowed_extension_ops);

        let artifact_span = tracing::info_span!("artifact");

        let src = match src {
            Some(src) => Some(src),
            None => {
                async {
                    match storage
                        .artifact
                        .get(fn_config.name_validated(), ArtifactKind::Function)
                        .await
                    {
                        Ok(val) => Some(val),
                        Err(err) => {
                            tracing::warn!(
                                "function '{}' not stored - {err}",
                                fn_config.name_validated()
                            );
                            None
                        }
                    }
                }
                .instrument(artifact_span)
                .await
            }
        };

        let mut fields = vec![Field {
            idx: 0,
            name: "account".into(),
            kind: Kind::String,
            ..Default::default()
        }];
        fields.extend_from_slice(&auth.config.access_token.claims[..]);

        let claims = Kind::Object {
            name: "claims".into(),
            fields,
        };

        let host_v1 = if let Some(src) = src {
            match &ffi.version {
                FfiVersion::V1 => {
                    let component = Component::from_binary(&engine, src.as_ref())?;

                    let (store, host) = runtime::v1::instantiate(
                        &engine,
                        &component,
                        host.map(ToString::to_string),
                        auth.clone(),
                        storage.clone(),
                        fn_config.secrets.clone(),
                        extensions.clone(),
                        claims.clone(),
                        can_auth_set_token_fields,
                        allowed_model_ops.clone(),
                        allowed_extension_ops.clone(),
                        can_model_insert
                            || can_model_update
                            || can_model_delete
                            || can_model_get
                            || can_model_query,
                        ffi.clone(),
                    )
                    .await?;

                    Arc::new(tokio::sync::Mutex::new(Some((store, host))))
                }
            }
        } else {
            Arc::new(tokio::sync::Mutex::new(None))
        };

        let reporting_endpoints = format!(
            "csp=\"http{}://{}/.ordinary/reports/csp\"",
            if secure { "s" } else { "" },
            domain,
        );

        let mut input = fn_config.input_validated().clone();
        let mut output = fn_config.output_validated().clone();

        input.sort_sub_fields();
        output.sort_sub_fields();

        tracing::info!("init");

        Ok(Self {
            host: host.map(ToString::to_string),
            app_config,
            domain,

            name: fn_config.name_validated().to_string(),
            ffi: ffi.clone(),
            claims,
            input,
            output,
            readonly: fn_config.readonly.unwrap_or(false),
            fn_config,

            secure,
            reporting_endpoints: HeaderValue::from_str(&reporting_endpoints)?,

            engine,
            host_v1,

            auth,
            storage,
            extensions,

            allowed_model_ops,
            allowed_extension_ops,

            can_auth_set_token_fields,

            can_model_insert,
            can_model_update,
            can_model_delete,

            can_model_get,
            can_model_query,
        })
    }

    #[instrument(skip_all, err)]
    pub async fn set(&self, src: &[u8]) -> anyhow::Result<()> {
        let storage_span = tracing::info_span!("storage");
        let span = storage_span.in_scope(|| tracing::info_span!("artifact"));

        let ffi = self.fn_config.ffi_validated();

        async {
            let artifact_kind = match ffi.version {
                FfiVersion::V1 => ArtifactKind::Function,
            };

            self.storage
                .artifact
                .put(&self.name, artifact_kind, src)
                .await
        }
        .instrument(span)
        .await?;

        match &ffi.version {
            FfiVersion::V1 => {
                let component = Component::new(&self.engine, src)?;
                let (store, host) = runtime::v1::instantiate(
                    &self.engine,
                    &component,
                    self.host.clone(),
                    self.auth.clone(),
                    self.storage.clone(),
                    self.fn_config.secrets.clone(),
                    self.extensions.clone(),
                    self.claims.clone(),
                    self.can_auth_set_token_fields,
                    self.allowed_model_ops.clone(),
                    self.allowed_extension_ops.clone(),
                    self.can_model_insert
                        || self.can_model_update
                        || self.can_model_delete
                        || self.can_model_get
                        || self.can_model_query,
                    self.ffi.clone(),
                )
                .await?;

                let mut lock = self.host_v1.lock().await;
                *lock = Some((store, host));
            }
        }

        Ok(())
    }

    pub fn format_to(ffi: &FfiConfig, args: Bytes, kind: &Kind) -> anyhow::Result<Bytes> {
        let res = match ffi.serialization {
            FfiSerialization::FlexBufferVector => args,
            FfiSerialization::Json => {
                let root = flexbuffers::Reader::get_root(args.as_ref())?;

                let json = flexbuffer_reader_to_json(kind, &root)?;
                let bytes = simd_json::to_vec(&json)?;

                Bytes::copy_from_slice(bytes.as_slice())
            }
        };

        Ok(res)
    }

    pub fn normalize_from(ffi: &FfiConfig, args: Bytes, kind: &Kind) -> anyhow::Result<Bytes> {
        let res = match ffi.serialization {
            FfiSerialization::FlexBufferVector => args,
            FfiSerialization::Json => {
                let mut builder =
                    flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
                let mut builder_vec = builder.start_vector();

                let mut json_bytes = args.as_ref().to_vec();
                let json: serde_json::Value = simd_json::from_slice(&mut json_bytes)?;

                json_to_flexbuffer_vec(kind, &json, &mut builder_vec)?;
                builder_vec.end_vector();

                Bytes::copy_from_slice(builder.view())
            }
        };

        Ok(res)
    }

    /// serialized flexbuffer vectors in/out
    #[expect(clippy::too_many_arguments)]
    pub async fn call(
        &self,
        args: Bytes,
        claims: Option<Bytes>,
        ip: &IpAddr,
        port: u16,
        req_host: &str,
        method: &http::Method,
        rid: &str,
        headers: &HeaderMap,
        path: &str,
        matched_path: &str,
        path_params: Vec<(String, String)>,
        query: Option<&str>,
        body: Option<Vec<u8>>,
    ) -> anyhow::Result<(Bytes, u16, HashMap<String, String>)> {
        match self.ffi.version {
            FfiVersion::V1 => {
                runtime::v1::call(
                    self,
                    args,
                    claims,
                    ip,
                    port,
                    req_host,
                    method,
                    rid,
                    headers,
                    path,
                    matched_path,
                    path_params,
                    query,
                    body,
                )
                .await
            }
        }
    }

    /// serialized flexbuffer vectors in, byte stream out
    #[expect(clippy::too_many_arguments)]
    pub async fn render(
        &self,
        args: Bytes,
        mode: RenderMode,
        ip: &IpAddr,
        port: u16,
        req_host: &str,
        method: &http::Method,
        rid: &str,
        headers: &HeaderMap,
        path: &str,
        matched_path: &str,
        path_params: Vec<(String, String)>,
        query: Option<&str>,
        body: Option<Vec<u8>>,
    ) -> anyhow::Result<(Bytes, u16, HashMap<String, String>)> {
        match self.ffi.version {
            FfiVersion::V1 => {
                runtime::v1::render(
                    self,
                    args,
                    mode,
                    ip,
                    port,
                    req_host,
                    method,
                    rid,
                    headers,
                    path,
                    matched_path,
                    path_params,
                    query,
                    body,
                )
                .await
            }
        }
    }
}
