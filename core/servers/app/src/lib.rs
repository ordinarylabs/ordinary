#![cfg_attr(docsrs, feature(doc_cfg))]
#![doc = include_str!("../README.md")]
#![warn(clippy::all, clippy::pedantic)]
#![allow(

// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

    clippy::missing_errors_doc,
    clippy::cast_precision_loss,
    clippy::match_wildcard_for_single_variants
)]

/// Client components for facilitating interaction with [`App`]
#[cfg(feature = "client")]
pub mod client;

/// Server components for setting up an [`App`]
#[cfg(feature = "server")]
pub mod server;
