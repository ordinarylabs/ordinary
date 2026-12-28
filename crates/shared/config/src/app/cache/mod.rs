// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::CompressionAlgorithm;
use arrayvec::ArrayVec;
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone)]
pub enum StoredCachePolicy {
    /// No eviction on clean or write. Constrained only by overall storage limit or `max_size`
    /// (if set). Will only be evicted if dependencies change and `evict_on_dependency_change`
    /// is set.
    Permanent,
    /// uses the [`quick_cache`](https://crates.io/crates/quick_cache) library
    QuickCache,
}

/// Render caching policy.
///
/// IMPORTANT: Very experimental, may not work as described. `policy: Permanent` is currently
/// the most likely to behave correctly.
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct StoredCache {
    pub policy: StoredCachePolicy,

    /// Which compression results should be stored.
    ///
    /// if empty or not provided, only `Uncompressed` is cached.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub compression: Option<CompressionAlgorithms>,

    #[serde(skip)]
    #[serde(default)]
    pub internal_compressions: Option<ArrayVec<CompressionAlgorithm, 5>>,

    /// Which data formats should be stored
    ///
    /// If none is supplied, defaults are `text/html` and `application/json`
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    // todo: when `schemars` & `utoipa` support smallvec2 `SmallVec<String, 2>`
    // todo: https://github.com/GREsau/schemars/pull/561 & https://github.com/juhaku/utoipa/pull/1691
    pub content_types: Option<Vec<String>>,

    #[serde(skip)]
    #[serde(default)]
    // todo: when `schemars` & `utoipa` support smallvec2 `SmallVec<String, 2>`
    // todo: https://github.com/GREsau/schemars/pull/561 & https://github.com/juhaku/utoipa/pull/1691
    pub internal_content_types: Option<Vec<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub key_on: Option<KeyOn>,

    /// Upper limit on the cumulative size of all cached responses
    /// for a given resource.
    ///
    /// Unit: bytes
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub max_size: Option<u64>,

    /// Upper limit on the number of cached responses stored at
    /// a given time, for a given resource.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub max_count: Option<usize>,

    /// Whether a cached item should also track the of models and content
    /// which it depends on, and evict when they are modified.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub evict_on_dependency_change: Option<bool>,
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub struct CompressionAlgorithms(pub Vec<CompressionAlgorithm>);

impl CompressionAlgorithms {
    #[must_use]
    pub(crate) fn get_list(&self) -> ArrayVec<CompressionAlgorithm, 5> {
        let mut list = ArrayVec::<CompressionAlgorithm, 5>::new();

        if self.0.is_empty() {
            list.push(CompressionAlgorithm::Uncompressed);
            return list;
        }

        let mut has_all = false;

        for alg in &self.0 {
            if *alg == CompressionAlgorithm::All {
                has_all = true;
            } else if !list.contains(alg) {
                list.push(alg.clone());
            }
        }

        if has_all {
            for alg in [
                CompressionAlgorithm::Brotli,
                CompressionAlgorithm::Zstd { level: 17 },
                CompressionAlgorithm::Deflate,
                CompressionAlgorithm::Gzip,
                CompressionAlgorithm::Uncompressed,
            ] {
                if !list.contains(&alg) {
                    list.push(alg);
                }
            }
        }

        list
    }
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct KeyOn {
    /// which params from the `path` to key on.
    ///
    /// i.e `/some/path/{key_on_me}` OR `/some/path/{*key_on_me}`
    /// would use `{ "path_params": ["key_on_me"] }`
    // todo: when `schemars` & `utoipa` support smallvec2 `SmallVec<String, 2>`
    // todo: https://github.com/GREsau/schemars/pull/561 & https://github.com/juhaku/utoipa/pull/1691
    pub path_params: Option<Vec<String>>,
    /// which keys from the `query` to key on.
    ///
    /// i.e `?some=123`
    /// `{ "query_keys": ["some"] }`
    // todo: when `schemars` & `utoipa` support smallvec2 `SmallVec<String, 2>`
    // todo: https://github.com/GREsau/schemars/pull/561 & https://github.com/juhaku/utoipa/pull/1691
    pub query_keys: Option<Vec<String>>,
    /// whether to key on a hash of the incoming
    /// request body.
    pub body_hash: Option<bool>,

    /// whether to check/store the `ETag` before everything else.
    ///
    /// defaults to `true` if not passed.
    pub etag: Option<bool>,
}
