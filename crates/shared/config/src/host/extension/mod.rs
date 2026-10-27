// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

pub mod native;

use crate::{
    Bindgen, FfiConfig, FfiSerialization, FfiVersion, LanguageToolchain, NATIVE_REGISTRY,
    StoredCache,
};
use ordinary_types::Kind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Configuration parameters for Ordinary Extensions.
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Clone, Default, Debug)]
pub struct HostExtensionConfig {
    /// Foreign function interface config
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub ffi: Option<FfiConfig>,
    /// Refers to the extension config in another location
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default, rename = "ref")]
    pub r#ref: Option<String>,

    /// extension name. must be unique.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub name: Option<String>,

    /// include if you're implementing OR including an extension
    /// from another host, registry or mirror.
    ///
    /// when set to `"native"` it will attempt to resolve extensions
    /// built into `ordinaryd`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub registry: Option<String>,

    /// which language the input binding WebAssembly
    /// Component should be compiled _from_.
    ///
    /// Note: because the bindings are compiled _to_
    /// a WebAssembly Component, with a companion WIT
    /// file, the resulting bindings can be used by any
    /// language that has WIT support.
    ///
    /// i.e. bindings compiled from Rust can be plugged
    /// into a Golang WebAssembly component.
    ///
    /// **Important**: if your FFI serialization format
    /// is JSON, or you are comfortable writing your own
    /// `FlexBuffer` vector accessors it is not necessary
    /// to generate the bindings (other than for reference
    /// in the `FlexBuffer` vector accessing case).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub bindgen: Option<Bindgen>,

    /// language for which the extension is built
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub toolchain: Option<LanguageToolchain>,
    /// build scripts for ensuring the WebAssembly components
    /// are composed properly at build time.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub build: Option<Vec<Vec<String>>>,
    /// path to the WASM component binary
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub bin: Option<String>,

    /// ops that the extension supports
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub ops: Option<BTreeMap<String, ExtensionOperation>>,

    /// List of build time environment variables.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub variables: Option<Vec<String>>,

    /// List of runtime secrets the extension can access.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub secrets: Option<Vec<String>>,

    /// Initial current working directory.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub cwd: Option<String>,

    /// which host facilities this extension has access to.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub access: Option<Vec<ExtensionAccessPermission>>,

    /// controls access for apps. if not included, only
    /// other host extensions may have access.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub apps: Option<AppsPermissions>,
}

impl HostExtensionConfig {
    #[expect(clippy::single_match)]
    pub fn load_bindgen(&mut self) {
        let extension_name = self.name_validated().to_owned();

        if let Some(registry) = &self.registry
            && registry == NATIVE_REGISTRY
        {
            self.ffi = Some(FfiConfig {
                version: FfiVersion::V1,
                serialization: FfiSerialization::FlexBufferVector,
            });
        }

        match self.bindgen {
            Some(Bindgen::V1Rust) => {
                self.ffi = Some(FfiConfig {
                    version: FfiVersion::V1,
                    serialization: FfiSerialization::FlexBufferVector,
                });

                let mut build = self.build.clone().unwrap_or_default();
                build.push(vec![
                    "sh".into(),
                    format!(".ordinary/{extension_name}/build.sh"),
                ]);
                self.build = Some(build);
                self.bin = Some(format!(".ordinary/{extension_name}/extension.wasm"));
            }
            _ => (),
        }
    }

    /// ## Panics
    ///
    /// This method panics if the `ffi` field has not been validated to be present
    #[must_use]
    pub fn ffi_validated(&self) -> &FfiConfig {
        self.ffi.as_ref().expect("FFI should be present")
    }

    /// ## Panics
    ///
    /// This method panics if the `name` field has not been validated to be present
    #[must_use]
    pub fn name_validated(&self) -> &str {
        self.name.as_deref().expect("Name should be present")
    }
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Clone, Default, Debug)]
pub struct ExtensionOperation {
    pub id: u16,

    pub input: Kind,
    pub output: Kind,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub readonly: Option<bool>,

    /// Persistent result cache configuration for `readonly`
    /// operations.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub cache: Option<StoredCache>,
    /// Max duration for the action.
    ///
    /// Unit: seconds
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub timeout: Option<u16>,
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone)]
pub enum ExtensionAccessPermission {
    /// allows extension to print to host's `stdout`
    Stdout,
    /// allows extension to print to host's `stderr`
    Stderr,
    /// allows for sharing network with the host
    Network,
    /// allows connection to a specific TCP socket
    TcpSocket(
        /// addr must parse to a Rust `std::net::SocketAddr`.
        /// i.e. `127.0.0.1:8080`
        String,
    ),
    /// allows connection to a specific UDP socket
    UdpSocket(
        /// addr must parse to a Rust `std::net::SocketAddr`.
        /// i.e. `127.0.0.1:8080`
        String,
    ),
    /// allows access to directories
    DirectoryMapping(
        /// host directory relative to application's `/extensions/{extension_name}/fs/` dir
        String,
        /// internal path/name from the extension's perspective
        String,
        /// whether the file is writeable
        bool,
    ),
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct AppsPermissions {
    /// apps that are explicitly allowed to call ops on this extension.
    ///
    /// if list includes `"*"` all apps not explicitly disallowed will have access.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub allow: Option<Vec<String>>,
    /// apps that are explicitly disallowed to call ops on this extension.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub deny: Option<Vec<String>>,
}
