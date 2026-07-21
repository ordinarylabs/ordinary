// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

use std::{collections::BTreeMap, path::Path, sync::Arc};

use ordinary_config::{IntegrationConfig, IntegrationProtocol, StorageLimits};
use ordinary_integration::Integration;
use ordinary_storage::{
    Storage,
    saferlmdb::{self, EnvBuilder},
};
use ordinary_test_utils::init_tracing_subscriber;
use ordinary_types::Kind;

#[tokio::test]
async fn integration() -> Result<(), Box<dyn std::error::Error>> {
    init_tracing_subscriber("integration");

    let store_dir = Path::new(".ordinary").join("store");

    if std::fs::read_dir(&store_dir).is_ok() {
        std::fs::remove_dir_all(&store_dir)?;
    }

    std::fs::create_dir_all(&store_dir)?;

    let env = Arc::new(unsafe {
        let mut env_builder = EnvBuilder::new()?;
        env_builder.set_maxreaders(126)?;
        env_builder.set_mapsize(16384 * 64 * 10)?;
        env_builder.set_maxdbs(13)?;
        env_builder.open(
            store_dir.to_str().expect("store dir is not str"),
            // &(saferlmdb::open::Flags::NORDAHEAD
            //                | saferlmdb::open::Flags::WRITEMAP
            //                | saferlmdb::open::Flags::MAPASYNC),
            &saferlmdb::open::Flags::NORDAHEAD,
            0o600,
        )?
    });

    let storage = Storage::new(
        StorageLimits::default(),
        vec![],
        vec![],
        [0u8; 32],
        &env,
        store_dir.join("search"),
        false,
    )?;

    let integration = Integration::new(
        IntegrationConfig {
            idx: 0,
            name: "test".into(),
            protocol: IntegrationProtocol::Http {
                method: "GET".into(),
                headers: vec![],
                send_encoding: ordinary_config::IntegrationProtocolHttpEncoding::Json,
                recv_encoding: ordinary_config::IntegrationProtocolHttpEncoding::Json,
            },
            endpoint: "https://jsonplaceholder.typicode.com/todos/1".into(),
            send: Kind::List {
                kind: Box::new(Kind::String),
            },
            recv: Kind::Object {
                name: "test".into(),
                fields: vec![],
            },
            secrets: None,
            timeout: None,
        },
        Arc::new(storage),
        &BTreeMap::new(),
        false,
        Arc::new(None),
        "example.com",
    )?;

    let mut send_builder = flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
    let mut send_builder_vec = send_builder.start_vector();

    send_builder_vec.push("one");
    send_builder_vec.push("two");
    send_builder_vec.push("three");

    send_builder_vec.end_vector();

    integration
        .invoke(send_builder.view(), uuid::Uuid::new_v4())
        .await?;

    Ok(())
}
