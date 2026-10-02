// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub enum Bindgen {
    #[default]
    #[serde(rename = "v1-rust")]
    V1Rust,
}

impl std::fmt::Display for Bindgen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::V1Rust => write!(f, "v1-rust"),
        }
    }
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub enum FfiVersion {
    #[default]
    V1,
}

/// Input/output serialization for module and host functions.
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub enum FfiSerialization {
    #[default]
    FlexBufferVector,
    Json,
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub struct FfiConfig {
    pub version: FfiVersion,
    pub serialization: FfiSerialization,
}

/// The language toolchain the function is built with.
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub enum LanguageToolchain {
    /// Function is written in the Rust programming language.
    ///
    /// Templates using [Askama](https://askama.rs/en/stable/).
    #[default]
    #[serde(rename = "rust")]
    Rs,
    /// Function is written in the C programming language.
    #[serde(rename = "c")]
    C,
    /// Function is written in the Lua programming language.
    #[serde(rename = "lua")]
    Lua,
    /// Function is written in JavaScript.
    #[serde(rename = "js")]
    Js,
    /// Function is written in TypeScript.
    #[serde(rename = "ts")]
    Ts,
    /// Function is written in the Go programming language.
    ///
    /// Templates using Go templates.
    #[serde(rename = "go")]
    Go,
    // todo: C,
    // todo: Zig,
    // todo: Cs,
    // todo: Lua,
    // todo: Cpp,
}

impl LanguageToolchain {
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Rs => "rust",
            Self::C => "c",
            Self::Lua => "lua",
            Self::Js => "js",
            Self::Ts => "ts",
            Self::Go => "go",
        }
    }
}

#[cfg(feature = "cli")]
impl std::fmt::Display for LanguageToolchain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rs => write!(f, "rust"),
            Self::C => write!(f, "c"),
            Self::Lua => write!(f, "lua"),
            Self::Js => write!(f, "js"),
            Self::Ts => write!(f, "ts"),
            Self::Go => write!(f, "go"),
        }
    }
}

#[cfg(feature = "cli")]
impl clap::ValueEnum for LanguageToolchain {
    fn value_variants<'a>() -> &'a [Self] {
        &[Self::Rs, Self::C, Self::Go, Self::Lua, Self::Js, Self::Ts]
    }

    fn to_possible_value(&self) -> Option<clap::builder::PossibleValue> {
        match self {
            Self::Rs => Some(clap::builder::PossibleValue::new("rust")),
            Self::C => Some(clap::builder::PossibleValue::new("c")),
            Self::Lua => Some(clap::builder::PossibleValue::new("lua")),
            Self::Js => Some(clap::builder::PossibleValue::new("js")),
            Self::Ts => Some(clap::builder::PossibleValue::new("ts")),
            Self::Go => Some(clap::builder::PossibleValue::new("go")),
        }
    }
}
