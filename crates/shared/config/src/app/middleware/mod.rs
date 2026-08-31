// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone)]
pub enum MiddlewareMechanism {
    Request { endpoint: String },
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone)]
pub enum MiddlewareValidationRule {
    /// if any of the rules included pass it is valid.
    #[cfg_attr(feature = "utoipa", schema(no_recursion))]
    Any(Vec<Box<MiddlewareValidationRule>>),
    /// only if all the rules pass is it valid.
    #[cfg_attr(feature = "utoipa", schema(no_recursion))]
    All(Vec<Box<MiddlewareValidationRule>>),
    /// if the rule is not true then it is valid.
    #[cfg_attr(feature = "utoipa", schema(no_recursion))]
    Not(Box<MiddlewareValidationRule>),

    /// status code that will allow the
    /// request to proceed.
    StatusCode(u16),
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, PartialOrd, PartialEq, Ord, Eq)]
pub enum MiddlewareValidationComponent {
    /// pass headers through to the validator
    Headers,
    /// append the path to the endpoint's path
    Path,
    /// append query string params from the request
    Query,
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone)]
pub enum MiddlewareOperation {
    Validate {
        rule: MiddlewareValidationRule,
        components: BTreeSet<MiddlewareValidationComponent>,
    },
}

/// configuration structure for HTTP middleware
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct MiddlewareConfig {
    /// name by which this middleware will be referenced
    /// on other resources
    pub name: String,

    /// the operation the middleware will perform
    pub operation: MiddlewareOperation,

    /// how the middleware operation will be performed
    pub mechanism: MiddlewareMechanism,
}
