// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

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
