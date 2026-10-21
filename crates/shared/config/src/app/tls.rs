// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub enum AppTls {
    #[default]
    LetsEncrypt,
    Secrets {
        key_name: String,
        cert_name: String,
    },
    FileSystem {
        key_path: String,
        cert_path: String,
    },
}
