// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use bytes::Bytes;
use ordinary_storage::RefDepth;

pub mod v1;

pub enum TxMessage {
    Insert(u8, Bytes),
    Update(u8, [u8; 16], Bytes),
    Delete(u8, [u8; 16]),
    Get(u8, u8, Bytes, RefDepth),
    Query(u8, u8, u8, Bytes, RefDepth),
    Commit,
}
