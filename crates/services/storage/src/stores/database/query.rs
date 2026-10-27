// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::stores::database::DatabaseStore;
use crate::{Accessor, RefDepth, Transaction};
use bytes::{BufMut, Bytes, BytesMut};
use flexbuffers::Reader;
use ordinary_config::DatabaseModelConfig;
use ordinary_types::{Kind, TimeUnit};
use saferlmdb::ReadTransaction;
use thiserror::Error;
use tracing::instrument;
use uuid::Uuid;

#[derive(Error, Debug)]
pub enum QueryError {
    #[error("no model for idx {0}")]
    ModelNotFound(u8),
    #[error("no field {1}, for model {0}")]
    FieldNotFound(String, u8),
    #[error("invalid expression {0}")]
    InvalidQueryExpression(u8),
    #[error("invalid value for kind {0}")]
    InvalidQueryValue(Kind),
    #[error("invalid kind for query: {0}")]
    InvalidQueryKind(Kind),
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
#[expect(clippy::too_many_lines)]
#[instrument(skip_all, fields(i = model_config.idx, nm = tracing::field::display(&model_config.name)), err)]
pub(crate) fn query(
    database: &DatabaseStore,
    model_config: &DatabaseModelConfig,
    field_idx: u8,
    expression: u8,
    query_value: &[u8],
    ref_depth: &RefDepth,
    txn: Option<Transaction<'_>>,
) -> anyhow::Result<Bytes, QueryError> {
    let exp = match expression {
        0 => "gte",
        1 => "lte",
        2 => "eq",
        3 => "gt",
        4 => "lt",
        5 => "begins_with",
        _ => return Err(QueryError::InvalidQueryExpression(expression)),
    };

    let query_value = if let Some(idx) = (field_idx as usize).checked_sub(1) {
        if let Some(field) = model_config.fields.get(idx) {
            match &field.kind {
                Kind::Bool => {
                    if query_value.len() != 1 {
                        return Err(QueryError::InvalidQueryValue(field.kind.clone()));
                    }
                    tracing::info!(f = field.idx, nm = %field.name, exp, v = query_value[0] == 1);
                    query_value
                }
                Kind::String | Kind::Url => {
                    tracing::info!(
                        f = field.idx,
                        nm = %field.name,
                        exp,
                        v = %std::str::from_utf8(query_value)?
                    );
                    query_value
                }
                Kind::Uuid => {
                    if query_value.len() == 16 {
                        let uuid: [u8; 16] = query_value[0..16]
                            .try_into()
                            .map_err(|_| QueryError::InvalidQueryValue(field.kind.clone()))?;
                        tracing::info!(
                            f = field.idx,
                            nm = %field.name,
                            v = %Uuid::from_bytes(uuid)
                        );
                        query_value
                    } else if query_value.len() == 36 {
                        let uuid = Uuid::parse_str(str::from_utf8(query_value)?)?;
                        tracing::info!(
                            f = field.idx,
                            nm = %field.name,
                            v = %uuid,
                        );
                        &uuid.into_bytes()
                    } else {
                        return Err(QueryError::InvalidQueryValue(field.kind.clone()));
                    }
                }
                Kind::Timestamp { unit, .. } => match &unit {
                    TimeUnit::Seconds => {
                        tracing::info!(
                            f = field.idx,
                            nm = %field.name,
                            exp,
                            v = i64::from_be_bytes(query_value.as_ref().try_into().map_err(|_| QueryError::InvalidQueryValue(field.kind.clone()))?)
                        );
                        query_value
                    }
                },
                Kind::I8 => {
                    tracing::info!(
                        f = field.idx,
                        nm = %field.name,
                        exp,
                        v = i8::from_be_bytes(query_value.as_ref().try_into().map_err(|_| QueryError::InvalidQueryValue(field.kind.clone()))?)
                    );
                    query_value
                }
                Kind::I16 => {
                    tracing::info!(
                        f = field.idx,
                        nm = %field.name,
                        exp,
                        v = i16::from_be_bytes(query_value.as_ref().try_into().map_err(|_| QueryError::InvalidQueryValue(field.kind.clone()))?)
                    );
                    query_value
                }
                Kind::I32 => {
                    tracing::info!(
                        f = field.idx,
                        nm = %field.name,
                        exp,
                        v = i32::from_be_bytes(query_value.as_ref().try_into().map_err(|_| QueryError::InvalidQueryValue(field.kind.clone()))?)
                    );
                    query_value
                }
                Kind::I64 => {
                    tracing::info!(
                        f = field.idx,
                        nm = %field.name,
                        exp,
                        v = i64::from_be_bytes(query_value.as_ref().try_into().map_err(|_| QueryError::InvalidQueryValue(field.kind.clone()))?)
                    );
                    query_value
                }
                Kind::U8 => {
                    tracing::info!(
                        f = field.idx,
                        nm = %field.name,
                        exp,
                        v = u8::from_be_bytes(query_value.as_ref().try_into().map_err(|_| QueryError::InvalidQueryValue(field.kind.clone()))?)
                    );
                    query_value
                }
                Kind::U16 => {
                    tracing::info!(
                        f = field.idx,
                        nm = %field.name,
                        exp,
                        v = u16::from_be_bytes(query_value.as_ref().try_into().map_err(|_| QueryError::InvalidQueryValue(field.kind.clone()))?)
                    );
                    query_value
                }
                Kind::U32 => {
                    tracing::info!(
                        f = field.idx,
                        nm = %field.name,
                        exp,
                        v = u32::from_be_bytes(query_value.as_ref().try_into().map_err(|_| QueryError::InvalidQueryValue(field.kind.clone()))?)
                    );
                    query_value
                }
                Kind::U64 => {
                    tracing::info!(
                        f = field.idx,
                        nm = %field.name,
                        exp,
                        v = u64::from_be_bytes(query_value.as_ref().try_into().map_err(|_| QueryError::InvalidQueryValue(field.kind.clone()))?)
                    );
                    query_value
                }
                Kind::F32 => {
                    tracing::info!(
                        f = field.idx,
                        nm = %field.name,
                        exp,
                        v = f32::from_be_bytes(query_value.as_ref().try_into().map_err(|_| QueryError::InvalidQueryValue(field.kind.clone()))?)
                    );
                    query_value
                }
                Kind::F64 => {
                    tracing::info!(
                        f = field.idx,
                        nm = %field.name,
                        exp,
                        v = f64::from_be_bytes(query_value.as_ref().try_into().map_err(|_| QueryError::InvalidQueryValue(field.kind.clone()))?)
                    );
                    query_value
                }
                _ => return Err(QueryError::InvalidQueryKind(field.kind.clone())),
            }
        } else {
            return Err(QueryError::FieldNotFound(
                model_config.name.clone(),
                field_idx,
            ));
        }
    } else if query_value.len() == 16 {
        let uuid: [u8; 16] = query_value[0..16]
            .try_into()
            .map_err(|_| QueryError::InvalidQueryValue(Kind::Uuid))?;
        tracing::info!(f = 0, nm = %"uuid", v = %Uuid::from_bytes(uuid));

        query_value
    } else if query_value.len() == 36 {
        let uuid = Uuid::parse_str(str::from_utf8(query_value)?)?;
        tracing::info!(f = 0, nm = %"uuid", v = %uuid);

        &uuid.into_bytes()
    } else {
        return Err(QueryError::InvalidQueryValue(Kind::Uuid));
    };

    let mut query_key = BytesMut::new();

    query_key.put_u8(model_config.idx);
    query_key.put_u8(field_idx);
    query_key.put(query_value);

    let mut count = 0;

    let mut builder = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
    let mut result = builder.start_vector();

    let txn = match txn {
        Some(txn) => txn,
        None => Transaction::Read(&ReadTransaction::new(database.env.clone())?),
    };

    match expression {
        // gte / gt
        0 | 3 => match txn {
            Transaction::Write(txn) => {
                {
                    let access = txn.access();

                    let mut cursor = txn.cursor(database.query_db.clone())?;
                    let (qk, keys) = cursor.seek_range_k(&access, query_key.as_ref())?;

                    if (expression == 0 || qk != query_key.as_ref())
                        && qk[0] == model_config.idx
                        && qk[1] == field_idx
                    {
                        count = get_for_keys(
                            database,
                            model_config,
                            &Accessor::Write(&access),
                            keys,
                            &mut result,
                            ref_depth,
                            count,
                        )?;
                    }

                    while let Ok((qk, keys)) = cursor.next::<[u8], [u8]>(&access)
                        && qk[0] == model_config.idx
                        && qk[1] == field_idx
                    {
                        count = get_for_keys(
                            database,
                            model_config,
                            &Accessor::Write(&access),
                            keys,
                            &mut result,
                            ref_depth,
                            count,
                        )?;
                    }
                }

                txn.commit()?;
            }
            Transaction::Read(txn) => {
                let access = txn.access();

                let mut cursor = txn.cursor(database.query_db.clone())?;
                let (qk, keys) = cursor.seek_range_k(&access, query_key.as_ref())?;

                if (expression == 0 || qk != query_key.as_ref())
                    && qk[0] == model_config.idx
                    && qk[1] == field_idx
                {
                    count = get_for_keys(
                        database,
                        model_config,
                        &Accessor::Const(&access),
                        keys,
                        &mut result,
                        ref_depth,
                        count,
                    )?;
                }

                while let Ok((qk, keys)) = cursor.next::<[u8], [u8]>(&access)
                    && qk[0] == model_config.idx
                    && qk[1] == field_idx
                {
                    count = get_for_keys(
                        database,
                        model_config,
                        &Accessor::Const(&access),
                        keys,
                        &mut result,
                        ref_depth,
                        count,
                    )?;
                }
            }
        },
        // lte / lt
        1 | 4 => match txn {
            Transaction::Write(txn) => {
                {
                    let access = txn.access();

                    let mut cursor = txn.cursor(database.query_db.clone())?;
                    let (qk, keys) = cursor.seek_range_k(&access, query_key.as_ref())?;

                    if expression == 1 && qk == query_key.as_ref() {
                        count = get_for_keys(
                            database,
                            model_config,
                            &Accessor::Write(&access),
                            keys,
                            &mut result,
                            ref_depth,
                            count,
                        )?;
                    }

                    while let Ok((qk, keys)) = cursor.prev::<[u8], [u8]>(&access)
                        && qk[0] == model_config.idx
                        && qk[1] == field_idx
                    {
                        count = get_for_keys(
                            database,
                            model_config,
                            &Accessor::Write(&access),
                            keys,
                            &mut result,
                            ref_depth,
                            count,
                        )?;
                    }
                }

                txn.commit()?;
            }
            Transaction::Read(txn) => {
                let access = txn.access();

                let mut cursor = txn.cursor(database.query_db.clone())?;
                let (qk, keys) = cursor.seek_range_k(&access, query_key.as_ref())?;

                if expression == 1 && qk == query_key.as_ref() {
                    count = get_for_keys(
                        database,
                        model_config,
                        &Accessor::Const(&access),
                        keys,
                        &mut result,
                        ref_depth,
                        count,
                    )?;
                }

                while let Ok((qk, keys)) = cursor.prev::<[u8], [u8]>(&access)
                    && qk[0] == model_config.idx
                    && qk[1] == field_idx
                {
                    count = get_for_keys(
                        database,
                        model_config,
                        &Accessor::Const(&access),
                        keys,
                        &mut result,
                        ref_depth,
                        count,
                    )?;
                }
            }
        },
        // eq
        2 => match txn {
            Transaction::Write(txn) => {
                {
                    let access = txn.access();
                    if let Ok(keys) =
                        access.get::<[u8], [u8]>(&database.query_db, query_key.as_ref())
                    {
                        count = get_for_keys(
                            database,
                            model_config,
                            &Accessor::Write(&access),
                            keys,
                            &mut result,
                            ref_depth,
                            count,
                        )?;
                    }
                }

                txn.commit()?;
            }
            Transaction::Read(txn) => {
                let access = txn.access();
                if let Ok(keys) = access.get::<[u8], [u8]>(&database.query_db, query_key.as_ref()) {
                    count = get_for_keys(
                        database,
                        model_config,
                        &Accessor::Const(&access),
                        keys,
                        &mut result,
                        ref_depth,
                        count,
                    )?;
                }
            }
        },
        // begins_with
        5 => {
            let query_key_len = query_key.len();

            match txn {
                Transaction::Write(txn) => {
                    {
                        let access = txn.access();

                        let mut cursor = txn.cursor(database.query_db.clone())?;
                        let (qk, keys) = cursor.seek_range_k(&access, query_key.as_ref())?;

                        if qk[0] == model_config.idx
                            && qk[1] == field_idx
                            && qk.len() >= query_key_len
                            && qk[..query_key_len] == query_key
                        {
                            count = get_for_keys(
                                database,
                                model_config,
                                &Accessor::Write(&access),
                                keys,
                                &mut result,
                                ref_depth,
                                count,
                            )?;
                        }

                        while let Ok((qk, keys)) = cursor.next::<[u8], [u8]>(&access)
                            && qk[0] == model_config.idx
                            && qk[1] == field_idx
                            && qk.len() >= query_key_len
                            && qk[..query_key_len] == query_key
                        {
                            count = get_for_keys(
                                database,
                                model_config,
                                &Accessor::Write(&access),
                                keys,
                                &mut result,
                                ref_depth,
                                count,
                            )?;
                        }
                    }

                    txn.commit()?;
                }
                Transaction::Read(txn) => {
                    let access = txn.access();

                    let mut cursor = txn.cursor(database.query_db.clone())?;
                    let (qk, keys) = cursor.seek_range_k(&access, query_key.as_ref())?;

                    if qk[0] == model_config.idx
                        && qk[1] == field_idx
                        && qk.len() >= query_key_len
                        && qk[..query_key_len] == query_key
                    {
                        count = get_for_keys(
                            database,
                            model_config,
                            &Accessor::Const(&access),
                            keys,
                            &mut result,
                            ref_depth,
                            count,
                        )?;
                    }

                    while let Ok((qk, keys)) = cursor.next::<[u8], [u8]>(&access)
                        && qk[0] == model_config.idx
                        && qk[1] == field_idx
                        && qk.len() >= query_key_len
                        && qk[..query_key_len] == query_key
                    {
                        count = get_for_keys(
                            database,
                            model_config,
                            &Accessor::Const(&access),
                            keys,
                            &mut result,
                            ref_depth,
                            count,
                        )?;
                    }
                }
            }
        }
        _ => {}
    }

    result.end_vector();
    tracing::info!(ct = count);

    Ok(Bytes::copy_from_slice(builder.view()))
}

fn get_for_keys(
    database: &DatabaseStore,
    model_config: &DatabaseModelConfig,
    access: &Accessor,
    keys: &[u8],
    result: &mut flexbuffers::VectorBuilder,
    ref_depth: &RefDepth,
    mut count: usize,
) -> anyhow::Result<usize> {
    let root = Reader::get_root(keys)?;

    for key in &root.as_vector() {
        let item_key_bytes = key.as_blob().0;

        let mut item_vec = result.start_vector();
        count = database.build_item(
            model_config,
            access,
            item_key_bytes,
            &mut item_vec,
            ref_depth,
            count,
        )?;

        item_vec.end_vector();
    }

    Ok(count)
}
