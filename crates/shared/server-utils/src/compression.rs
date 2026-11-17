// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use async_compression::Level;
use async_compression::tokio::write::{BrotliEncoder, GzipEncoder, ZlibEncoder, ZstdEncoder};
use bytes::Bytes;
use hashbrown::HashMap;
use tokio::io::AsyncWriteExt;

pub async fn get_compressed(payload: &[u8], compression: &str, level: Option<Level>) -> Bytes {
    match compression {
        "gzip" => {
            let mut encoder = GzipEncoder::new(Vec::new());
            if let Err(err) = encoder.write_all(payload.as_ref()).await {
                tracing::error!(%err, file = %file!(), line = %line!());
            }
            if let Err(err) = encoder.shutdown().await {
                tracing::error!(%err, file = %file!(), line = %line!());
            }
            Bytes::copy_from_slice(encoder.into_inner().as_slice())
        }
        "zstd" => {
            let mut encoder =
                ZstdEncoder::with_quality(Vec::new(), level.unwrap_or(Level::Precise(17)));
            if let Err(err) = encoder.write_all(payload).await {
                tracing::error!(%err, file = %file!(), line = %line!());
            }
            if let Err(err) = encoder.shutdown().await {
                tracing::error!(%err, file = %file!(), line = %line!());
            }
            Bytes::copy_from_slice(encoder.into_inner().as_slice())
        }
        "br" => {
            let mut encoder = BrotliEncoder::new(Vec::new());
            if let Err(err) = encoder.write_all(payload).await {
                tracing::error!(%err, file = %file!(), line = %line!());
            }
            if let Err(err) = encoder.shutdown().await {
                tracing::error!(%err, file = %file!(), line = %line!());
            }
            Bytes::copy_from_slice(encoder.into_inner().as_slice())
        }
        "deflate" => {
            let mut encoder = ZlibEncoder::new(Vec::new());
            if let Err(err) = encoder.write_all(payload).await {
                tracing::error!(%err, file = %file!(), line = %line!());
            }
            if let Err(err) = encoder.shutdown().await {
                tracing::error!(%err, file = %file!(), line = %line!());
            }
            Bytes::copy_from_slice(encoder.into_inner().as_slice())
        }
        _ => Bytes::copy_from_slice(payload),
    }
}

pub async fn get_compressed_all(payload: &[u8]) -> HashMap<String, Bytes> {
    let mut compression_map = HashMap::with_capacity(4);

    for compression in ["gzip", "zstd", "br", "deflate"] {
        compression_map.insert(
            compression.to_owned(),
            get_compressed(payload, compression, None).await,
        );
    }

    compression_map
}
