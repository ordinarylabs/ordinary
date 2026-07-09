#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::missing_errors_doc, clippy::cast_sign_loss)]

// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

mod ffi;
pub mod query;

#[cfg(feature = "build")]
pub mod build;

use anyhow::bail;
use bytes::Bytes;
use flexbuffers::VectorReader;
use hashbrown::HashMap;
use http::{HeaderName, HeaderValue, StatusCode};
use ordinary_auth::Auth;
use ordinary_config::{
    ContentDefinition, Global, ModelConfig, OrdinaryConfig, StoredCachePolicy, TemplateConfig,
    TemplateFfiSerialization, TemplateFfiVersion,
};
use ordinary_storage::{ArtifactKind, CacheRead, Storage};
use ordinary_types::{Field, Kind, flexbuffer_reader_to_json, json_to_flexbuffer_vec};
use parking_lot::RwLock;
use std::sync::Arc;
use std::time::Duration;
use tracing::{Instrument, info_span, instrument};
use wasmtime::component::Component;

use wasmtime::{Module, Store};

use crate::query::exec;
use crate::query::{Include, Query, QueryKind};
use ordinary_utils::REPORTING_ENDPOINTS;
pub use wasmtime::Engine;

#[cfg(feature = "studio")]
const IFRAME_RESIZER_CHILD_URL: &str = "https://cdn.jsdelivr.net/npm/@iframe-resizer/child@5.5.9";

#[derive(Clone, Debug, PartialEq)]
pub enum TemplateResult {
    Result(Bytes),
    StatusCode(StatusCode),
}

type HostV2 = Arc<tokio::sync::Mutex<Option<(Store<ffi::v2::ComponentRunStates>, ffi::v2::Host_)>>>;

#[derive(Clone)]
pub struct OrdinaryTemplate {
    domain: String,
    version: String,
    canonical: String,

    pub idx: u8,
    pub mime: HeaderValue,
    pub reporting_endpoints: (HeaderName, HeaderValue),
    pub config: TemplateConfig,

    pub cache_control: Option<String>,
    pub csp: Arc<RwLock<Option<HeaderValue>>>,

    globals: Option<Bytes>,
    fields: Option<Bytes>,

    engine: Engine,
    module: Arc<RwLock<Option<Module>>>,
    host_v2: HostV2,

    input_kind: Kind,

    storage: Arc<Storage>,

    queries: Option<Vec<(Query, QueryKind, Vec<Include>)>>,
}

impl OrdinaryTemplate {
    #[allow(clippy::too_many_lines, clippy::too_many_arguments)]
    #[instrument(
        name = "tmp"
        skip_all,
        fields(i, nm),
        err
    )]
    pub async fn new(
        domain: &str,
        version: &str,
        canonical: &str,

        globals_list: Option<Vec<Global>>,

        secure: bool,

        src: Option<Bytes>,

        config: TemplateConfig,
        auth: Arc<Auth>,
        model_map: &HashMap<String, ModelConfig>,
        content_map: &HashMap<String, ContentDefinition>,

        engine: Engine,
        storage: Arc<Storage>,
    ) -> anyhow::Result<OrdinaryTemplate> {
        tracing::Span::current().record("i", config.idx);
        tracing::Span::current().record("nm", tracing::field::display(config.name_validated()));

        let (module, host_v2, csp) = if let Some(src) = src {
            let root = flexbuffers::Reader::get_root(src.as_ref())?;
            let root_vec = root.as_vector();

            let csp = if matches!(
                config.mime_validated(),
                "text/html" | "text/html; charset=utf-8" | "text/xml"
            ) {
                Some(HeaderValue::from_str(root_vec.idx(0).as_str())?)
            } else {
                None
            };

            let csp = Arc::new(RwLock::new(csp));

            match &config.ffi.version {
                TemplateFfiVersion::V1 => (
                    Arc::new(RwLock::new(Some(Module::new(
                        &engine,
                        root_vec.idx(1).as_blob().0,
                    )?))),
                    Arc::new(tokio::sync::Mutex::new(None)),
                    csp,
                ),
                TemplateFfiVersion::V2 => {
                    let component = Component::from_binary(&engine, root_vec.idx(1).as_blob().0)?;

                    let (store, host) = ffi::v2::instantiate(&engine, &component).await?;
                    (
                        Arc::new(RwLock::new(None)),
                        Arc::new(tokio::sync::Mutex::new(Some((store, host)))),
                        csp,
                    )
                }
            }
        } else {
            (
                Arc::new(RwLock::new(None)),
                Arc::new(tokio::sync::Mutex::new(None)),
                Arc::new(RwLock::new(None)),
            )
        };

        tracing::info!("init");

        let globals = if let Some(template_globals) = &globals_list {
            let mut globals = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
            let mut globals_vec = globals.start_vector();

            for global in template_globals {
                if let Err(err) =
                    json_to_flexbuffer_vec(&global.kind, &global.value, &mut globals_vec)
                {
                    tracing::error!(%err);
                }
            }

            globals_vec.end_vector();
            Some(Bytes::copy_from_slice(globals.view()))
        } else {
            None
        };

        let fields = if let Some(template_fields) = &config.fields {
            let mut fields = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
            let mut fields_vec = fields.start_vector();

            for field in template_fields {
                if let Err(err) = json_to_flexbuffer_vec(&field.kind, &field.value, &mut fields_vec)
                {
                    tracing::error!(%err);
                }
            }

            fields_vec.end_vector();
            Some(Bytes::copy_from_slice(fields.view()))
        } else {
            None
        };

        let (queries, input_kind) = query::structure::construct(
            globals_list.as_ref(),
            &config,
            &Some(auth.config.clone()),
            model_map,
            content_map,
        )?;

        let mut cache_control = String::new();

        if let Some(cache) = &config.cache
            && let Some(http_cache) = &cache.http
            && let Some(http_cache_control) = &http_cache.cache_control
        {
            // todo: make the default configurable by the API server
            http_cache_control.header_value(&mut cache_control, "")?;
        } else {
            // todo: set a default for the cache control (dictated by Ordinary API Server)
        }

        let reporting_endpoints = format!(
            "csp=\"http{}://{domain}/.ordinary/reports/csp\"",
            if secure { "s" } else { "" }
        );

        Ok(OrdinaryTemplate {
            domain: domain.to_string(),
            version: version.to_string(),
            canonical: canonical.to_string(),

            idx: config.idx_validated(),
            mime: HeaderValue::from_str(config.mime_validated())?,
            reporting_endpoints: (
                REPORTING_ENDPOINTS,
                HeaderValue::from_str(reporting_endpoints.as_str())?,
            ),

            config,

            cache_control: if cache_control.is_empty() {
                None
            } else {
                Some(cache_control)
            },

            csp,

            engine,
            module,
            storage,

            input_kind,
            globals,
            fields,

            queries: if queries.is_empty() {
                None
            } else {
                Some(queries)
            },

            host_v2,
        })
    }

    pub fn start_tasks(&self) {
        if let Some(cache_config) = &self.config.cache
            && let Some(stored_cache) = &cache_config.stored
        {
            let storage_clone = self.storage.clone();

            let cache_config_clone = stored_cache.clone();
            let idx = self.config.idx_validated();

            let template_span = info_span!("tmp", i = idx, nm = %self.config.name_validated());

            let cache_span = template_span.in_scope(|| info_span!("cache"));

            if let StoredCachePolicy::Permanent = stored_cache.policy {
                // don't start the cache_clean task
            } else {
                // todo: pass this default and a range check from Ordinary API
                let (mut clean_min, mut clean_max) =
                    cache_config_clone.clean_interval.unwrap_or((60, 60 * 3));

                clean_min *= 1000;
                clean_max *= 1000;

                tokio::spawn(async move {
                    loop {
                        // todo: break on app kill

                        let cache_clean_interval_ms = rand::random_range(clean_min..clean_max);

                        tokio::time::sleep(Duration::from_millis(cache_clean_interval_ms)).await;

                        async {
                            if let Err(err) = storage_clone
                                .cache
                                .clean_cache(&CacheRead::Template, &cache_config_clone, idx)
                                .await
                            {
                                tracing::error!(%err, "failed to clean cache");
                            }
                        }
                        .instrument(cache_span.clone())
                        .await;
                    }
                });
            }
        }
    }

    #[instrument(skip_all, err)]
    pub async fn set_wasm(
        &self,
        src: &[u8],
        app_config: &OrdinaryConfig,
        csp_style: Option<Vec<String>>,
        csp_script: Option<Vec<String>>,
        secure: bool,
    ) -> anyhow::Result<()> {
        let storage_span = info_span!("storage");
        let span = storage_span.in_scope(|| info_span!("artifact"));

        #[cfg(feature = "studio")]
        let script_urls = Some(vec![IFRAME_RESIZER_CHILD_URL.to_string()]);

        #[cfg(not(feature = "studio"))]
        let script_urls = None;

        let csp_string = self.config.csp.clone().unwrap_or_default().build_string(
            &app_config.csp.clone().unwrap_or_default(),
            csp_style,
            csp_script,
            script_urls,
            secure,
            app_config.has_ordinary_actions() || app_config.auth.is_some(),
        );

        let mut builder = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
        let mut builder_vec = builder.start_vector();

        builder_vec.push(csp_string.as_str());
        builder_vec.push(flexbuffers::Blob(src));

        builder_vec.end_vector();

        span.in_scope(|| match &self.config.ffi.version {
            TemplateFfiVersion::V1 => {
                self.storage
                    .artifact
                    .put(self.idx, ArtifactKind::TemplateWasiP1, builder.view())
            }
            TemplateFfiVersion::V2 => {
                self.storage
                    .artifact
                    .put(self.idx, ArtifactKind::TemplateWasiP2, builder.view())
            }
        })?;

        {
            match &self.config.ffi.version {
                TemplateFfiVersion::V1 => {
                    let module = Module::new(&self.engine, src)?;
                    let mut lock = self.module.write();

                    *lock = Some(module);
                }
                TemplateFfiVersion::V2 => {
                    let component = Component::new(&self.engine, src)?;
                    let (store, host) = ffi::v2::instantiate(&self.engine, &component).await?;

                    let mut lock = self.host_v2.lock().await;
                    *lock = Some((store, host));
                }
            }
        }

        if let Ok(mime) = self.mime.to_str()
            && matches!(mime, "text/html" | "text/html; charset=utf-8" | "text/xml")
        {
            let mut lock = self.csp.write();

            *lock = Some(HeaderValue::from_str(csp_string.as_str())?);
            drop(lock);
        }

        let span = storage_span.in_scope(|| info_span!("cache"));

        async {
            self.storage
                .cache
                .artifact_evict(CacheRead::Template, self.idx)
                .await
        }
        .instrument(span)
        .await?;

        Ok(())
    }

    pub fn serialize_fields(
        &self,
        args: Bytes,
        additional_fields: Option<Vec<Field>>,
    ) -> anyhow::Result<Bytes> {
        let res = match &self.config.ffi.serialization {
            TemplateFfiSerialization::FlexBufferVector => args,
            TemplateFfiSerialization::Json => {
                if let TemplateFfiVersion::V1 = &self.config.ffi.version {
                    bail!("json serialization not supported for < v2");
                }

                let root = flexbuffers::Reader::get_root(args.as_ref())?;
                let input_kind = if let Some(additional_fields) = additional_fields {
                    if let Kind::Object { name: _, fields } = &self.input_kind {
                        let mut fields = fields.clone();

                        for field in additional_fields {
                            fields.push(field);
                        }

                        &Kind::Object {
                            name: String::new(),
                            fields,
                        }
                    } else {
                        &self.input_kind
                    }
                } else {
                    &self.input_kind
                };

                let json = flexbuffer_reader_to_json(input_kind, &root)?;
                let bytes = simd_json::to_vec(&json)?;

                Bytes::copy_from_slice(bytes.as_slice())
            }
        };

        Ok(res)
    }

    #[instrument(skip_all, err)]
    pub async fn render(
        &self,
        host: &str,
        path: &str,
        params: Option<String>,
        // message and code
        error: Option<(String, u16)>,
        // svg qr_code, account and recovery_codes
        totp: Option<(String, String, String)>,
        claims: &Option<VectorReader<&[u8]>>,
    ) -> anyhow::Result<TemplateResult> {
        let (args, additional_fields) = self.query(host, path, params, error, totp, claims)?;

        let res = match &self.config.ffi.version {
            TemplateFfiVersion::V1 => ffi::v1::call(self, args),
            TemplateFfiVersion::V2 => ffi::v2::call(self, args, additional_fields).await,
        };

        #[cfg(feature = "studio")]
        {
            if self.config.mime_validated().contains("html") {
                let res = res?;

                return match res {
                    TemplateResult::StatusCode(_) => Ok(res),
                    TemplateResult::Result(bytes) => {
                        let str = std::str::from_utf8(bytes.as_ref())?;

                        let res = if str.contains("<head>") {
                            str.replace("<head>", &format!(r#"<head><script async src="{IFRAME_RESIZER_CHILD_URL}"></script>"#))
                        } else {
                            str.replace("<html lang=en>", &format!(r#"<html lang=en><script async src="{IFRAME_RESIZER_CHILD_URL}"></script>"#))
                        };

                        Ok(TemplateResult::Result(Bytes::copy_from_slice(
                            res.as_bytes(),
                        )))
                    }
                };
            }
        }

        res
    }

    // accepts token + bound arguments and then uses config to go request all the stuff
    #[allow(clippy::too_many_lines)]
    #[instrument(skip_all, err)]
    pub fn query(
        &self,
        host: &str,
        path: &str,
        params: Option<String>,
        // message and code
        error: Option<(String, u16)>,
        // svg qr_code, account and recovery_codes
        totp: Option<(String, String, String)>,
        claims: &Option<VectorReader<&[u8]>>,
    ) -> anyhow::Result<(Bytes, Option<Vec<Field>>)> {
        let mut builder = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
        let mut vec_builder = builder.start_vector();

        let mut additional_fields: Option<Vec<Field>> = None;

        match &self.config.ffi.version {
            TemplateFfiVersion::V1 => {
                exec::v1(self, path, claims.as_ref(), &mut vec_builder)?;

                if let Some(error) = error {
                    let mut error_builder = vec_builder.start_vector();

                    error_builder.push(error.0.as_str());
                    error_builder.push(error.1);

                    error_builder.end_vector();
                }

                if let Some(totp) = totp {
                    let mut totp_builder = vec_builder.start_vector();

                    totp_builder.push(totp.0.as_str());
                    totp_builder.push(totp.1.as_str());

                    let mut recovery_codes_vec = totp_builder.start_vector();

                    let mut chunk = String::new();

                    for (i, c) in totp.2.chars().enumerate() {
                        if i != 0 && i % 11 == 0 {
                            recovery_codes_vec.push(chunk.as_str());
                            chunk = String::new();
                        } else {
                            chunk = format!("{chunk}{c}");
                        }
                    }

                    recovery_codes_vec.end_vector();

                    totp_builder.end_vector();
                }

                vec_builder.push(host);

                if let Some(globals) = &self.globals {
                    vec_builder.push(flexbuffers::Blob(globals.as_ref()));
                }
                if let Some(fields) = &self.fields {
                    vec_builder.push(flexbuffers::Blob(fields.as_ref()));
                }
            }
            TemplateFfiVersion::V2 => {
                vec_builder.push(self.domain.as_str());
                vec_builder.push(self.version.as_str());
                vec_builder.push(self.canonical.as_str());

                vec_builder.push(host);

                // todo: push query params (serde_html_form)

                if let Some(globals) = &self.globals {
                    vec_builder.push(flexbuffers::Blob(globals.as_ref()));
                }
                if let Some(fields) = &self.fields {
                    vec_builder.push(flexbuffers::Blob(fields.as_ref()));
                }

                // todo: push flags

                let mut content_builder =
                    flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
                let mut model_builder =
                    flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);

                let mut vec_content_builder = content_builder.start_vector();
                let mut vec_model_builder = model_builder.start_vector();

                let (has_content, has_models) = exec::v2(
                    self,
                    path,
                    params.as_ref(),
                    claims.as_ref(),
                    &mut vec_content_builder,
                    &mut vec_model_builder,
                )?;

                vec_content_builder.end_vector();
                vec_model_builder.end_vector();

                if has_content {
                    vec_builder.push(flexbuffers::Blob(content_builder.view()));
                }
                if has_models {
                    vec_builder.push(flexbuffers::Blob(model_builder.view()));
                }

                if let Some(error) = error {
                    if let TemplateFfiSerialization::Json = &self.config.ffi.serialization {
                        let error_field = Field {
                            name: "error".into(),
                            kind: Kind::Object {
                                name: String::new(),
                                fields: vec![
                                    Field {
                                        name: "message".into(),
                                        kind: Kind::String,
                                        ..Default::default()
                                    },
                                    Field {
                                        name: "code".into(),
                                        kind: Kind::U16,
                                        ..Default::default()
                                    },
                                ],
                            },
                            ..Default::default()
                        };

                        if let Some(additional_fields) = additional_fields.as_mut() {
                            additional_fields.push(error_field);
                        } else {
                            additional_fields = Some(vec![error_field]);
                        }
                    }

                    let mut error_builder = vec_builder.start_vector();

                    error_builder.push(error.0.as_str());
                    error_builder.push(error.1);

                    error_builder.end_vector();
                }

                if let Some(totp) = totp {
                    if let TemplateFfiSerialization::Json = &self.config.ffi.serialization {
                        let totp_field = Field {
                            name: "totp".into(),
                            kind: Kind::Object {
                                name: String::new(),
                                fields: vec![
                                    Field {
                                        name: "qr_code".into(),
                                        kind: Kind::String,
                                        ..Default::default()
                                    },
                                    Field {
                                        name: "account".into(),
                                        kind: Kind::String,
                                        ..Default::default()
                                    },
                                    Field {
                                        name: "reqovery_codes".into(),
                                        kind: Kind::List {
                                            kind: Box::new(Kind::String),
                                        },
                                        ..Default::default()
                                    },
                                ],
                            },
                            ..Default::default()
                        };

                        if let Some(additional_fields) = additional_fields.as_mut() {
                            additional_fields.push(totp_field);
                        } else {
                            additional_fields = Some(vec![totp_field]);
                        }
                    }

                    let mut totp_builder = vec_builder.start_vector();

                    totp_builder.push(totp.0.as_str());
                    totp_builder.push(totp.1.as_str());

                    let mut recovery_codes_vec = totp_builder.start_vector();

                    let mut chunk = String::new();

                    for (i, c) in totp.2.chars().enumerate() {
                        if i != 0 && i % 11 == 0 {
                            recovery_codes_vec.push(chunk.as_str());
                            chunk = String::new();
                        } else {
                            chunk = format!("{chunk}{c}");
                        }
                    }

                    recovery_codes_vec.end_vector();

                    totp_builder.end_vector();
                }
            }
        }

        vec_builder.end_vector();

        Ok((Bytes::copy_from_slice(builder.view()), additional_fields))
    }
}
