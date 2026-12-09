#![doc = include_str!("../README.md")]
#![doc = include_str!("../docs/extension-config-reference.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

#[cfg(feature = "build")]
pub mod build;
#[cfg(feature = "modify")]
pub mod modify;
pub mod native;
pub mod runtime;

use bytes::Bytes;
use hashbrown::HashMap;
use http::HeaderMap;
use ordinary_config::extension::ExtensionOperation;
use ordinary_config::{
    AppExtensionConfig, HostExtensionConfig, NATIVE_REGISTRY, OrdinaryAppConfig,
};
use ordinary_server_utils::{SERVER, WrappedRedactedHashingAlg};
use ordinary_storage::{ArtifactKind, OrdinaryStorage};
use ordinary_types::Kind;
use reqwest::redirect::Policy;
use rustc_hash::FxHashMap;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tracing::{Instrument, instrument};
use wasmtime::component::Component;
use wasmtime::{Engine, Store};

type HostV1 =
    Arc<tokio::sync::Mutex<Option<(Store<runtime::v1::ComponentRunStates>, runtime::v1::Host_)>>>;

pub struct OrdinaryExtension {
    host: Option<String>,

    host_config: HostExtensionConfig,
    base_path: PathBuf,

    is_native: bool,
    name: String,

    // todo: consider nohash-hasher
    operations: FxHashMap<u16, ExtensionOperation>,
    operations_string_map: HashMap<String, ExtensionOperation>,

    engine: Engine,
    extension_v1: HostV1,

    reqwest_client: Option<reqwest::Client>,
    log_headers: bool,
    log_ips: bool,
    redacted_hash: Arc<Option<WrappedRedactedHashingAlg>>,
}

impl OrdinaryExtension {
    #[instrument(name = "ext" skip_all, fields(nm = tracing::field::display(name.as_str()), registry = tracing::field::display(app_config.registry.as_str())), err)]
    #[expect(clippy::too_many_arguments)]
    pub async fn new(
        host: Option<String>,
        name: String,
        host_config: HostExtensionConfig,
        app_config: AppExtensionConfig,
        base_path: &Path,
        src: Option<Bytes>,
        storage: Arc<OrdinaryStorage>,
        engine: Engine,
        log_headers: bool,
        log_ips: bool,
        redacted_hash: Arc<Option<WrappedRedactedHashingAlg>>,
    ) -> anyhow::Result<Self> {
        let mut operations = FxHashMap::default();
        let mut operations_string_map = HashMap::new();

        if let Some(ops) = &host_config.ops {
            for (name, op) in ops {
                operations.insert(op.id, op.clone());
                operations_string_map.insert(name.clone(), op.clone());
            }
        }

        let artifact_span = tracing::info_span!("artifact");

        let is_native = app_config.registry == NATIVE_REGISTRY;

        let src = if is_native {
            None
        } else {
            match src {
                Some(src) => Some(src),
                None => {
                    async {
                        match storage
                            .artifact
                            .get(
                                &name,
                                ArtifactKind::Extension {
                                    registry: &app_config.registry,
                                },
                            )
                            .await
                        {
                            Ok(val) => Some(val),
                            Err(err) => {
                                tracing::warn!("extension '{}' not stored - {err}", name);
                                None
                            }
                        }
                    }
                    .instrument(artifact_span)
                    .await
                }
            }
        };

        let extension_v1 = if let Some(src) = src {
            let component = Component::from_binary(&engine, src.as_ref())?;

            let (store, host) = runtime::v1::instantiate(
                host.clone(),
                &host_config,
                base_path,
                &engine,
                &component,
            )
            .await?;

            Arc::new(tokio::sync::Mutex::new(Some((store, host))))
        } else {
            Arc::new(tokio::sync::Mutex::new(None))
        };

        let reqwest_client = (is_native && name == "http").then_some(
            reqwest::Client::builder()
                .use_rustls_tls()
                .redirect(Policy::none())
                .user_agent(SERVER)
                .build()?,
        );

        tracing::info!("init");

        Ok(OrdinaryExtension {
            host,

            host_config,
            base_path: base_path.to_path_buf(),

            name,
            is_native,

            operations,
            operations_string_map,
            engine,
            extension_v1,

            reqwest_client,
            log_headers,
            log_ips,
            redacted_hash,
        })
    }

    #[instrument(skip_all, err)]
    pub async fn set(&self, src: &[u8]) -> anyhow::Result<()> {
        let component = Component::new(&self.engine, src)?;
        let (store, extension) = runtime::v1::instantiate(
            self.host.clone(),
            &self.host_config,
            &self.base_path,
            &self.engine,
            &component,
        )
        .await?;

        {
            let mut lock = self.extension_v1.lock().await;
            *lock = Some((store, extension));
        }

        Ok(())
    }

    #[must_use]
    pub fn operation_io(&self, op: u16) -> Option<(Kind, Kind)> {
        self.operations
            .get(&op)
            .map(|op| (op.input.clone(), op.output.clone()))
    }

    #[must_use]
    pub fn operation_io_by_name(&self, op: &String) -> Option<(Kind, Kind)> {
        self.operations_string_map
            .get(op)
            .map(|op| (op.input.clone(), op.output.clone()))
    }

    #[must_use]
    pub fn operation_id_by_name(&self, op: &String) -> Option<u16> {
        self.operations_string_map.get(op).map(|op| op.id)
    }

    #[expect(clippy::too_many_arguments)]
    #[instrument(name = "ext::admin" skip_all, fields(nm = tracing::field::display(self.name.as_str())), err)]
    pub async fn admin(
        &self,
        app_config: &OrdinaryAppConfig,
        perms: Option<&[u8]>,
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
        if self.is_native {
            match self.name.as_str() {
                "http" => native::http::admin().await,
                _ => Ok((Bytes::new(), 404, HashMap::new())),
            }
        } else {
            runtime::v1::admin(
                self,
                app_config,
                perms,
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

    #[instrument(name = "ext" skip_all, fields(nm = tracing::field::display(self.name.as_str())), err)]
    pub async fn call(
        &self,
        op: u16,
        args: Bytes,
    ) -> anyhow::Result<(Bytes, u16, HashMap<String, String>)> {
        if self.is_native {
            match self.name.as_str() {
                "http" => {
                    native::http::call(
                        self,
                        op,
                        args,
                        self.log_headers,
                        self.log_ips,
                        &self.redacted_hash,
                    )
                    .await
                }
                _ => Ok((Bytes::new(), 404, HashMap::new())),
            }
        } else {
            runtime::v1::call(self, op, args).await
        }
    }
}
