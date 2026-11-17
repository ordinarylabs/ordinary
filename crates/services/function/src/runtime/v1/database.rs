// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use super::ComponentRunStates;
use super::ordinary::host::database::{
    Expression, Host, HostBoxedRefDepth, HostRawDb, RefDepth as CtxRefDepth, Tx,
};
use crate::OrdinaryFunction;
use crate::runtime::TxMessage;
use anyhow::anyhow;
use bytes::Bytes;
use crossbeam_channel::Sender;
use ordinary_config::{FfiSerialization, FunctionAccessDatabaseOps};
use ordinary_storage::{RefDepth, Transaction};
use uuid::Uuid;
use wasmtime::bail;
use wasmtime::component::Resource;

impl Host for ComponentRunStates {}

#[expect(dead_code)]
pub struct CtxBoxedRefDepth(RefDepth);

#[expect(clippy::unused_async_trait_impl)]
impl HostBoxedRefDepth for ComponentRunStates {
    async fn new(&mut self, _init: CtxRefDepth) -> wasmtime::Result<Resource<CtxBoxedRefDepth>> {
        Ok(self
            .resource_table
            .push(CtxBoxedRefDepth(RefDepth(vec![])))?)
    }

    async fn unbox(&mut self, _rep: Resource<CtxBoxedRefDepth>) -> wasmtime::Result<CtxRefDepth> {
        Ok(vec![])
    }

    async fn drop(&mut self, rep: Resource<CtxBoxedRefDepth>) -> wasmtime::Result<()> {
        let _ = self.resource_table.delete(rep)?;
        Ok(())
    }
}

pub struct TxChannel(Option<Sender<(TxMessage, oneshot::Sender<anyhow::Result<Bytes>>)>>);

#[expect(clippy::unused_async_trait_impl)]
impl HostRawDb for ComponentRunStates {
    #[expect(clippy::too_many_lines)]
    async fn new(&mut self, kind: Tx) -> wasmtime::Result<Result<Resource<TxChannel>, String>> {
        if !self.can_model_access {
            bail!("function does not have permissions to access models");
        }

        let tx_components = match &kind {
            Tx::None => TxChannel(None),
            Tx::Read | Tx::Write => {
                let storage = self.storage.clone();

                let (sender, receiver) = crossbeam_channel::bounded::<(
                    TxMessage,
                    oneshot::Sender<anyhow::Result<Bytes>>,
                )>(64);

                // todo: use a thread pool? (rayon::ThreadPool)
                std::thread::spawn(move || match kind {
                    Tx::Read => {
                        if let Ok(read_txn) = storage.read_txn() {
                            while let Ok((msg, send_back)) = receiver.recv() {
                                let result = match msg {
                                    TxMessage::Get(model, field, payload, ref_depth) => send_back
                                        .send(
                                            storage
                                                .database
                                                .get(
                                                    model,
                                                    field,
                                                    &payload[..],
                                                    &ref_depth,
                                                    Some(Transaction::Read(&read_txn)),
                                                )
                                                .map_err(Into::into),
                                        ),
                                    TxMessage::Query(
                                        model,
                                        field,
                                        expression,
                                        payload,
                                        ref_depth,
                                    ) => send_back.send(
                                        storage
                                            .database
                                            .query(
                                                model,
                                                field,
                                                expression,
                                                &payload[..],
                                                &ref_depth,
                                                Some(Transaction::Read(&read_txn)),
                                            )
                                            .map_err(Into::into),
                                    ),
                                    TxMessage::Commit => {
                                        if let Err(err) = send_back.send(Ok(Bytes::new())) {
                                            tracing::error!(%err, file = %file!(), line = %line!());
                                        }

                                        break;
                                    }
                                    _ => send_back.send(Err(anyhow!(
                                        "cannot execute a write operation with a read transaction"
                                    ))),
                                };

                                if let Err(err) = result {
                                    tracing::error!(%err, file = %file!(), line = %line!());
                                }
                            }
                        }
                    }
                    Tx::Write => {
                        if let Ok(mut write_txn) = storage.write_txn() {
                            while let Ok((msg, send_back)) = receiver.recv() {
                                if let Ok(child_txn) = write_txn.child_tx() {
                                    let result = match msg {
                                        TxMessage::Get(model, field, payload, ref_depth) => {
                                            send_back.send(
                                                storage
                                                    .database
                                                    .get(
                                                        model,
                                                        field,
                                                        &payload[..],
                                                        &ref_depth,
                                                        Some(Transaction::Write(child_txn)),
                                                    )
                                                    .map_err(Into::into),
                                            )
                                        }
                                        TxMessage::Query(
                                            model,
                                            field,
                                            expression,
                                            payload,
                                            ref_depth,
                                        ) => send_back.send(
                                            storage
                                                .database
                                                .query(
                                                    model,
                                                    field,
                                                    expression,
                                                    &payload[..],
                                                    &ref_depth,
                                                    Some(Transaction::Write(child_txn)),
                                                )
                                                .map_err(Into::into),
                                        ),
                                        TxMessage::Insert(idx, payload) => send_back.send(
                                            storage
                                                .database
                                                .insert(idx, &payload[..], Some(child_txn))
                                                .map(|res| Bytes::copy_from_slice(&res[..]))
                                                .map_err(Into::into),
                                        ),
                                        TxMessage::Update(idx, uuid, payload) => send_back.send(
                                            storage
                                                .database
                                                .update(idx, uuid, &payload[..], Some(child_txn))
                                                .map(|()| Bytes::new())
                                                .map_err(Into::into),
                                        ),
                                        TxMessage::Delete(idx, payload) => send_back.send(
                                            storage
                                                .database
                                                .delete(idx, payload, Some(child_txn))
                                                .map(|()| Bytes::new())
                                                .map_err(Into::into),
                                        ),
                                        TxMessage::Commit => {
                                            if let Err(err) = send_back.send(Ok(Bytes::new())) {
                                                tracing::error!(%err, file = %file!(), line = %line!());
                                            }

                                            break;
                                        }
                                    };

                                    if let Err(err) = result {
                                        tracing::error!(%err, file = %file!(), line = %line!());
                                    }
                                }
                            }

                            if let Err(err) = write_txn.commit() {
                                tracing::error!(%err, file = %file!(), line = %line!());
                            }
                        }
                    }
                    Tx::None => unreachable!("'None' handled already"),
                });

                TxChannel(Some(sender))
            }
        };

        Ok(Ok(self.resource_table.push(tx_components)?))
    }

    async fn get(
        &mut self,
        rep: Resource<TxChannel>,
        model_idx: u8,
        field_idx: u8,
        index_value: Vec<u8>,
        _ref_depth: Option<CtxRefDepth>,
    ) -> wasmtime::Result<Result<Vec<u8>, String>> {
        let Some((ops, read_one_kind, _)) = self.allowed_database_model_ops.get(&model_idx) else {
            bail!("function does not have permissions to get models");
        };

        if !ops.contains(&FunctionAccessDatabaseOps::Get) {
            bail!("function does not have permissions to get models");
        }

        let tx = self.resource_table.get(&rep)?;

        if let Some(chan) = &tx.0 {
            let (tx, rx) = oneshot::channel();

            if let Err(err) = chan.send((
                TxMessage::Get(
                    model_idx,
                    field_idx,
                    Bytes::copy_from_slice(&index_value),
                    RefDepth(vec![]),
                ),
                tx,
            )) {
                return Ok(Err(err.to_string()));
            }

            match rx.recv() {
                Ok(res) => Ok(res.map_err(|err| err.to_string()).map(|val| val.to_vec())),
                Err(err) => Ok(Err(err.to_string())),
            }
        } else {
            Ok(self
                .storage
                .database
                .get(model_idx, field_idx, &index_value, &RefDepth(vec![]), None)
                .map_err(|err| err.to_string())
                .and_then(|val| {
                    OrdinaryFunction::format_to(&self.ffi, val, read_one_kind)
                        .map_err(|err| err.to_string())
                        .map(|val| val.to_vec())
                }))
        }
    }

    async fn query(
        &mut self,
        rep: Resource<TxChannel>,
        model_idx: u8,
        field_idx: u8,
        exp: Expression,
        query_value: Vec<u8>,
        _ref_depth: Option<CtxRefDepth>,
    ) -> wasmtime::Result<Result<Vec<u8>, String>> {
        let expression = match exp {
            Expression::Gte => 0,
            Expression::Lte => 1,
            Expression::Eq => 2,
            Expression::Gt => 3,
            Expression::Lt => 4,
            Expression::BeginsWith => 5,
        };

        let Some((ops, _, read_many_kind)) = self.allowed_database_model_ops.get(&model_idx) else {
            bail!("function does not have permissions to query models");
        };

        if !ops.contains(&FunctionAccessDatabaseOps::Query) {
            bail!("function does not have permissions to query models");
        }

        let tx = self.resource_table.get(&rep)?;

        if let Some(chan) = &tx.0 {
            let (tx, rx) = oneshot::channel();

            if let Err(err) = chan.send((
                TxMessage::Query(
                    model_idx,
                    field_idx,
                    expression,
                    Bytes::copy_from_slice(&query_value),
                    RefDepth(vec![]),
                ),
                tx,
            )) {
                return Ok(Err(err.to_string()));
            }

            match rx.recv() {
                Ok(res) => Ok(res.map_err(|err| err.to_string()).map(|val| val.to_vec())),
                Err(err) => Ok(Err(err.to_string())),
            }
        } else {
            Ok(self
                .storage
                .database
                .query(
                    model_idx,
                    field_idx,
                    expression,
                    &query_value,
                    &RefDepth(vec![]),
                    None,
                )
                .map_err(|err| err.to_string())
                .and_then(|val| {
                    OrdinaryFunction::format_to(&self.ffi, val, read_many_kind)
                        .map_err(|err| err.to_string())
                        .map(|val| val.to_vec())
                }))
        }
    }

    async fn insert(
        &mut self,
        rep: Resource<TxChannel>,
        model_idx: u8,
        item: Vec<u8>,
    ) -> wasmtime::Result<Result<Vec<u8>, String>> {
        let Some((ops, write_kind, _)) = self.allowed_database_model_ops.get(&model_idx) else {
            bail!("function does not have permissions to insert models");
        };

        if !ops.contains(&FunctionAccessDatabaseOps::Insert) {
            bail!("function does not have permissions to insert models");
        }

        let item = match OrdinaryFunction::normalize_from(
            &self.ffi,
            Bytes::copy_from_slice(item.as_slice()),
            write_kind,
        ) {
            Ok(c) => c,
            Err(err) => return Ok(Err(err.to_string())),
        };

        let tx = self.resource_table.get(&rep)?;

        if let Some(chan) = &tx.0 {
            let (tx, rx) = oneshot::channel();

            if let Err(err) = chan.send((
                TxMessage::Insert(model_idx, Bytes::copy_from_slice(&item)),
                tx,
            )) {
                return Ok(Err(err.to_string()));
            }

            match rx.recv() {
                Ok(res) => Ok(res.map_err(|err| err.to_string()).map(|res| res.to_vec())),
                Err(err) => Ok(Err(err.to_string())),
            }
        } else {
            Ok(self
                .storage
                .database
                .insert(model_idx, &item, None)
                .map_err(|err| err.to_string())
                .map(|res| match self.ffi.serialization {
                    FfiSerialization::FlexBufferVector => res.to_vec(),
                    FfiSerialization::Json => Uuid::from_bytes(res).to_string().as_bytes().to_vec(),
                }))
        }
    }

    async fn update(
        &mut self,
        rep: Resource<TxChannel>,
        model_idx: u8,
        uuid: Vec<u8>,
        item: Vec<u8>,
    ) -> wasmtime::Result<Result<(), String>> {
        let Some((ops, write_kind, _)) = self.allowed_database_model_ops.get(&model_idx) else {
            bail!("function does not have permissions to update models");
        };

        if !ops.contains(&FunctionAccessDatabaseOps::Update) {
            bail!("function does not have permissions to update models");
        }

        let item = match OrdinaryFunction::normalize_from(
            &self.ffi,
            Bytes::copy_from_slice(item.as_slice()),
            write_kind,
        ) {
            Ok(c) => c,
            Err(err) => return Ok(Err(err.to_string())),
        };

        let uuid_bytes = uuid_from_bytes(uuid)?;

        let tx = self.resource_table.get(&rep)?;

        if let Some(chan) = &tx.0 {
            let (tx, rx) = oneshot::channel();

            if let Err(err) = chan.send((
                TxMessage::Update(model_idx, uuid_bytes, Bytes::copy_from_slice(&item)),
                tx,
            )) {
                return Ok(Err(err.to_string()));
            }

            match rx.recv() {
                Ok(res) => Ok(res.map_err(|err| err.to_string()).map(|_| ())),
                Err(err) => Ok(Err(err.to_string())),
            }
        } else {
            Ok(self
                .storage
                .database
                .update(model_idx, uuid_bytes, &item, None)
                .map_err(|err| err.to_string()))
        }
    }

    async fn delete(
        &mut self,
        rep: Resource<TxChannel>,
        model_idx: u8,
        uuid: Vec<u8>,
    ) -> wasmtime::Result<Result<(), String>> {
        let Some((ops, _, _)) = self.allowed_database_model_ops.get(&model_idx) else {
            bail!("function does not have permissions to delete models");
        };

        if !ops.contains(&FunctionAccessDatabaseOps::Delete) {
            bail!("function does not have permissions to delete models");
        }

        let uuid_bytes = uuid_from_bytes(uuid)?;

        let tx = self.resource_table.get(&rep)?;

        if let Some(chan) = &tx.0 {
            let (tx, rx) = oneshot::channel();

            if let Err(err) = chan.send((TxMessage::Delete(model_idx, uuid_bytes), tx)) {
                return Ok(Err(err.to_string()));
            }

            match rx.recv() {
                Ok(res) => Ok(res.map_err(|err| err.to_string()).map(|_| ())),
                Err(err) => Ok(Err(err.to_string())),
            }
        } else {
            Ok(self
                .storage
                .database
                .delete(model_idx, uuid_bytes, None)
                .map_err(|err| err.to_string()))
        }
    }

    async fn drop(&mut self, rep: Resource<TxChannel>) -> wasmtime::Result<()> {
        let tx = self.resource_table.get(&rep)?;

        if let Some(chan) = &tx.0 {
            let (tx, rx) = oneshot::channel();

            chan.send((TxMessage::Commit, tx))?;
            let _ = rx.recv()?;
        }

        let _ = self.resource_table.delete(rep)?;

        Ok(())
    }
}

fn uuid_from_bytes(uuid: Vec<u8>) -> wasmtime::Result<[u8; 16]> {
    if uuid.len() == 16 {
        let uuid_bytes: [u8; 16] = match uuid.try_into() {
            Ok(arr) => arr,
            Err(_) => bail!("couldn't convert uuid to [u8; 16]"),
        };

        Ok(uuid_bytes)
    } else if uuid.len() == 36 {
        let uuid = match str::from_utf8(&uuid) {
            Ok(uuid_str) => match Uuid::parse_str(uuid_str) {
                Ok(uuid) => uuid,
                Err(err) => bail!(err),
            },
            Err(err) => bail!(err),
        };

        let uuid_bytes: &[u8; 16] = uuid.as_bytes();
        Ok(*uuid_bytes)
    } else {
        bail!("uuid is not 16 or 36 bytes");
    }
}
