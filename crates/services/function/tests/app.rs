// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

mod common;
use common::v1;

use hashbrown::HashMap;
use ordinary_auth::OrdinaryAuth;
use ordinary_config::StorageLimits;
use ordinary_storage::{
    OrdinaryStorage,
    saferlmdb::{self, EnvBuilder},
};
use ordinary_test_utils::init_tracing_subscriber;
use std::{error::Error, path::Path, sync::Arc};

#[tokio::test]
async fn integration() -> Result<(), Box<dyn Error>> {
    init_tracing_subscriber("function");

    let data_dir = Path::new(".ordinary");
    let store_dir = data_dir.join("data");

    if std::fs::read_dir(&store_dir).is_ok() {
        std::fs::remove_dir_all(&store_dir)?;
    }

    std::fs::create_dir_all(&store_dir)?;

    let env = Arc::new(unsafe {
        let mut env_builder = EnvBuilder::new()?;
        env_builder.set_maxreaders(126)?;
        env_builder.set_mapsize(16384 * 64 * 10)?;
        env_builder.set_maxdbs(12)?;
        env_builder.open(
            store_dir.to_str().expect("store dir is not str"),
            // &(saferlmdb::open::Flags::NORDAHEAD
            //                | saferlmdb::open::Flags::WRITEMAP
            //                | saferlmdb::open::Flags::MAPASYNC),
            &saferlmdb::open::Flags::NORDAHEAD,
            0o600,
        )?
    });

    let auth = Arc::new(OrdinaryAuth::new(
        "example.com".into(),
        None,
        [0u8; 32],
        env.clone(),
    )?);

    let model_configs = vec![];

    let storage = Arc::new(
        OrdinaryStorage::new(
            StorageLimits::default(),
            model_configs.clone(),
            [0u8; 32],
            &env,
            false,
            Some(data_dir.join("functions")),
            None,
        )
        .await?,
    );

    let mut model_map = HashMap::new();
    for model_config in model_configs {
        model_map.insert(model_config.name.clone(), model_config);
    }

    v1::test(&auth, &storage, &mut model_map).await?;

    Ok(())
}
