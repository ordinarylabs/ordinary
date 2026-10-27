// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::{Bindgen, FfiConfig, FfiSerialization, FfiVersion, LanguageToolchain, StoredCache};
use ordinary_types::Kind;
use serde::{Deserialize, Serialize};

/// Configuration parameters for Ordinary Functions.
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub struct FunctionConfig {
    /// Foreign function interface config
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub ffi: Option<FfiConfig>,
    /// Refers to the function config in another location
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default, rename = "ref")]
    pub r#ref: Option<String>,

    /// Function name. Must be unique.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub name: Option<String>,

    /// whether the function is readonly
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub readonly: Option<bool>,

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
    /// language for which the function builds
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

    /// What to check the token fields against. If unset
    /// function is public.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub protected: Option<bool>,
    /// Which Ordinary Application resources and
    /// host extensions this function has access to.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub access: Option<Vec<FunctionAccessPermission>>,

    /// Input definition for the action.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub input: Option<Kind>,
    /// Output definition for the action.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub output: Option<Kind>,

    /// Persistent result cache configuration for `readonly`
    /// functions.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub cache: Option<StoredCache>,

    /// List of build time environment variables.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub variables: Option<Vec<String>>,

    /// List of runtime secrets the function can access.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub secrets: Option<Vec<String>>,

    /// Max duration for the action.
    ///
    /// Unit: seconds
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub timeout: Option<u16>,
}

impl FunctionConfig {
    #[expect(clippy::single_match)]
    pub fn load_bindgen(&mut self) {
        let function_name = self.name_validated().to_owned();

        match self.bindgen {
            Some(Bindgen::V1Rust) => {
                self.ffi = Some(FfiConfig {
                    version: FfiVersion::V1,
                    serialization: FfiSerialization::FlexBufferVector,
                });

                let mut build = self.build.clone().unwrap_or_default();
                build.push(vec![
                    "sh".into(),
                    format!(".ordinary/{function_name}/build.sh"),
                ]);
                self.build = Some(build);
                self.bin = Some(format!(".ordinary/{function_name}/function.wasm"));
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

    /// ## Panics
    ///
    /// This method panics if the `accepts` field has not been validated to be present
    #[must_use]
    pub fn input_validated(&self) -> &Kind {
        self.input.as_ref().expect("Input should be present")
    }

    /// ## Panics
    ///
    /// This method panics if the `returns` field has not been validated to be present
    #[must_use]
    pub fn output_validated(&self) -> &Kind {
        self.output.as_ref().expect("Output should be present")
    }
}

/// Model operations that a function is allowed to make.
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, PartialOrd, PartialEq, Eq, Hash)]
pub enum FunctionAccessDatabaseOps {
    /// Can create an item for this model.
    Insert,
    /// Can get an item for this model by UUID or Index.
    Get,
    /// Can query an item for this model by queryable field.
    Query,
    /// Can update an item for this model.
    Update,
    /// Can delete an item for this model.
    Delete,
}

/// Auth operations that a function can make.
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone)]
pub enum FunctionAccessAuthOps {
    /// Allows the function the ability to set
    /// a user's access token fields/claims.
    SetClaims,
}

/// Defines access permissions that an Ordinary
/// Function can configure.
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone)]
pub enum FunctionAccessPermission {
    /// Provides the function access to a given model.
    Database {
        /// Name of the model.
        model: String,
        /// List of allowed operations that the function
        /// can take on the model.
        ops: Vec<FunctionAccessDatabaseOps>,
    },
    /// Provides the function access to Ordinary Auth.
    Auth {
        /// Which operations the function is allowed to take.
        ops: Vec<FunctionAccessAuthOps>,
    },
    /// provides functions access to Ordinary Extensions
    /// that its parent app has access to.
    Extension {
        /// name of the extension the function has access to
        name: String,
        /// names of the ops that the function has access to
        ops: Vec<String>,
    },
}
