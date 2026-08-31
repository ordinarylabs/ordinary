// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::stores::database::DatabaseStore;
use crate::{Accessor, RefDepth, Transaction};
use bytes::BytesMut;
use bytes::{BufMut, Bytes};
use ordinary_config::DatabaseModelConfig;
use ordinary_types::Kind;
use saferlmdb::ReadTransaction;
use thiserror::Error;
use tracing::instrument;
use uuid::Uuid;

#[derive(Error, Debug)]
pub enum GetError {
    #[error("no model for idx {0}")]
    ModelNotFound(u8),
    #[error("no field {1}, for model {0}")]
    FieldNotFound(String, u8),
    #[error("primary key not present in database")]
    ItemNotFound,
    #[error("invalid value for kind {0}")]
    InvalidIndexValue(Kind),
    #[error("invalid kind for query: {0}")]
    InvalidIndexKind(Kind),
    #[error("(FlexBuffers) {0}")]
    FlexBuffersReaderError(#[from] flexbuffers::ReaderError),
    #[error("(LMDB) {0}")]
    LmdbError(#[from] saferlmdb::Error),
    #[error("(uuid) {0}")]
    UuidError(#[from] uuid::Error),
    #[error(transparent)]
    Utf8Error(#[from] std::str::Utf8Error),
    #[error(transparent)]
    Anyhow(#[from] anyhow::Error),
}

#[inline]
#[allow(clippy::too_many_lines)]
#[instrument(skip_all, fields(i = model_config.idx, nm = tracing::field::display(&model_config.name)))]
pub(crate) fn get(
    database: &DatabaseStore,
    model_config: &DatabaseModelConfig,
    field_idx: u8,
    index_value: &[u8],
    ref_depth: &RefDepth,
    txn: Option<Transaction<'_>>,
) -> anyhow::Result<Bytes, GetError> {
    let res = inner(
        database,
        model_config,
        field_idx,
        index_value,
        ref_depth,
        txn,
    );

    if let Err(err) = &res {
        #[allow(clippy::single_match_else)]
        match err {
            GetError::ItemNotFound => tracing::warn!("item not found"),
            _ => tracing::error!("{err}"),
        }
    }

    res
}

#[inline]
#[allow(clippy::too_many_lines)]
fn inner(
    database: &DatabaseStore,
    model_config: &DatabaseModelConfig,
    field_idx: u8,
    index_value: &[u8],
    ref_depth: &RefDepth,
    txn: Option<Transaction>,
) -> Result<Bytes, GetError> {
    let index_value = if let Some(idx) = (field_idx as usize).checked_sub(1) {
        if let Some(field) = model_config.fields.get(idx) {
            match field.kind {
                Kind::String | Kind::Url => {
                    tracing::info!(
                        f = field.idx,
                        nm = %field.name,
                        v = %std::str::from_utf8(index_value)?
                    );
                    index_value
                }
                Kind::Uuid => {
                    if index_value.len() == 16 {
                        let uuid: [u8; 16] = index_value[0..16]
                            .try_into()
                            .map_err(|_| GetError::InvalidIndexValue(field.kind.clone()))?;
                        tracing::info!(
                            f = field.idx,
                            nm = %field.name,
                            v = %Uuid::from_bytes(uuid)
                        );
                        index_value
                    } else if index_value.len() == 36 {
                        let uuid = Uuid::parse_str(str::from_utf8(index_value)?)?;
                        tracing::info!(
                            f = field.idx,
                            nm = %field.name,
                            v = %uuid
                        );
                        &uuid.into_bytes()
                    } else {
                        return Err(GetError::InvalidIndexValue(field.kind.clone()));
                    }
                }
                _ => return Err(GetError::InvalidIndexKind(field.kind.clone())),
            }
        } else {
            return Err(GetError::FieldNotFound(
                model_config.name.clone(),
                field_idx,
            ));
        }
    } else if index_value.len() == 16 {
        let uuid: [u8; 16] = index_value[0..16]
            .try_into()
            .map_err(|_| GetError::InvalidIndexValue(Kind::Uuid))?;
        tracing::info!(f = 0, nm = %"uuid", v = %Uuid::from_bytes(uuid));

        index_value
    } else if index_value.len() == 36 {
        let uuid = Uuid::parse_str(str::from_utf8(index_value)?)?;
        tracing::info!(f = 0, nm = %"uuid", v = %uuid);

        &uuid.into_bytes()
    } else {
        return Err(GetError::InvalidIndexValue(Kind::Uuid));
    };

    let mut index_key = BytesMut::new();

    index_key.put_u8(model_config.idx);
    index_key.put_u8(field_idx);
    index_key.put(index_value);

    let mut result_builder = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
    let mut item_vec = result_builder.start_vector();

    let txn = match txn {
        Some(txn) => txn,
        None => Transaction::Read(&ReadTransaction::new(database.env.clone())?),
    };

    let count = match txn {
        Transaction::Write(txn) => {
            let count = {
                let access = txn.access();
                let Ok(item_key) = access.get::<[u8], [u8]>(&database.index_db, index_key.as_ref())
                else {
                    return Err(GetError::ItemNotFound);
                };

                database.build_item(
                    model_config,
                    &Accessor::Write(&access),
                    item_key,
                    &mut item_vec,
                    ref_depth,
                    0,
                )?
            };

            txn.commit()?;
            count
        }
        Transaction::Read(txn) => {
            let access = txn.access();
            let Ok(item_key) = access.get::<[u8], [u8]>(&database.index_db, index_key.as_ref())
            else {
                return Err(GetError::ItemNotFound);
            };

            database.build_item(
                model_config,
                &Accessor::Const(&access),
                item_key,
                &mut item_vec,
                ref_depth,
                0,
            )?
        }
    };

    tracing::info!(ct = count);
    item_vec.end_vector();

    Ok(Bytes::copy_from_slice(result_builder.view()))
}
