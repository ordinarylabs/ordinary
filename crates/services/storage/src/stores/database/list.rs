// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::stores::database::DatabaseStore;
use crate::{Accessor, RefDepth};
use bytes::{BufMut, Bytes, BytesMut};
use ordinary_config::DatabaseModelConfig;
use saferlmdb::ReadTransaction;
use tracing::instrument;

#[instrument(skip_all, fields(i = model_config.idx, nm = tracing::field::display(&model_config.name)), err)]
pub(crate) fn list(
    database: &DatabaseStore,
    model_config: &DatabaseModelConfig,
    cursor: Option<&[u8]>,
) -> anyhow::Result<Bytes> {
    let mut index_key = BytesMut::new();

    index_key.put_u8(model_config.idx);
    index_key.put_u8(0);

    if let Some(cursor) = cursor {
        index_key.put(cursor);
    }

    let mut count = 0;

    let mut builder = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
    let mut result = builder.start_vector();

    let txn = ReadTransaction::new(database.env.clone())?;
    let access = txn.access();

    let mut cursor = txn.cursor(database.index_db.clone())?;

    let (k, v) = cursor.seek_range_k(&access, index_key.as_ref())?;

    if k[0] == model_config.idx && k[1] == 0 {
        let mut first_item_vec = result.start_vector();
        count = database.build_item(
            model_config,
            &Accessor::Const(&access),
            v,
            &mut first_item_vec,
            &RefDepth(vec![]),
            count,
        )?;
        first_item_vec.end_vector();
    }

    while let Ok((k, v)) = cursor.next::<[u8], [u8]>(&access) {
        if k[1] != 0 {
            break;
        }

        if k[0] == model_config.idx {
            let mut item_vec = result.start_vector();
            count = database.build_item(
                model_config,
                &Accessor::Const(&access),
                v,
                &mut item_vec,
                &RefDepth(vec![]),
                count,
            )?;
            item_vec.end_vector();
        } else {
            break;
        }
    }

    result.end_vector();
    tracing::info!(ct = count);

    Ok(Bytes::copy_from_slice(builder.view()))
}
