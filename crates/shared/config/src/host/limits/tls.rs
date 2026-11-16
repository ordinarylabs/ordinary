// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, PartialEq, PartialOrd)]
/// where the application secrets can be stored/retrieved from
pub enum Source {
    Acme,
    Secrets,
    FileSystem,
    SelfSigned,
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct TlsLimits {
    pub source: Vec<Source>,
}

impl Default for TlsLimits {
    fn default() -> Self {
        Self {
            source: vec![Source::Acme, Source::Secrets],
        }
    }
}
