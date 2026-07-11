// Copyright (C) 2026 Ordinary Labs, LLC.
//
// SPDX-License-Identifier: AGPL-3.0-only

mod common;
use crate::common::{v1, v2};

use hashbrown::HashMap;
use ordinary_auth::Auth;
use ordinary_config::{ContentDefinition, StorageLimits};
use ordinary_storage::{
    Storage,
    saferlmdb::{self, EnvBuilder},
};
use ordinary_test_utils::init_tracing_subscriber;
use ordinary_types::ContentObject;
use std::{error::Error, path::Path, sync::Arc};

#[tokio::test]
async fn integration() -> Result<(), Box<dyn Error>> {
    init_tracing_subscriber("template");

    let store_dir = Path::new(".ordinary").join("store");

    if fs_err::read_dir(&store_dir).is_ok() {
        fs_err::remove_dir_all(&store_dir)?;
    }

    fs_err::create_dir_all(&store_dir)?;

    let env = Arc::new(unsafe {
        let mut env_builder = EnvBuilder::new()?;
        env_builder.set_maxreaders(126)?;
        env_builder.set_mapsize(16384 * 64 * 10)?;
        env_builder.set_maxdbs(13)?;
        env_builder.open(
            store_dir.to_str().expect("store dir to str"),
            // &(saferlmdb::open::Flags::NORDAHEAD
            //                | saferlmdb::open::Flags::WRITEMAP
            //                | saferlmdb::open::Flags::MAPASYNC),
            &saferlmdb::open::Flags::NORDAHEAD,
            0o600,
        )?
    });

    let auth = Arc::new(Auth::new(
        "example.com".into(),
        None,
        [0u8; 32],
        env.clone(),
    )?);

    let model_configs = vec![];

    let mut content_def_bytes = include_bytes!("def.content.json").to_vec();
    let content_def: ContentDefinition = simd_json::from_slice(content_def_bytes.as_mut_slice())?;

    let content_defs = vec![content_def];

    let storage = Arc::new(Storage::new(
        StorageLimits::default(),
        model_configs.clone(),
        content_defs.clone(),
        [0u8; 32],
        &env,
        store_dir.join("search"),
        false,
    )?);

    let mut content_objs_bytes = include_bytes!("objs.content.json").to_vec();
    let content_objects: Vec<ContentObject> =
        simd_json::from_slice(content_objs_bytes.as_mut_slice())?;

    storage.content.update(&content_objects)?;

    let mut model_map = HashMap::new();
    for model_config in model_configs {
        model_map.insert(model_config.name.clone(), model_config);
    }

    let mut content_map = HashMap::new();
    for content_def in content_defs {
        content_map.insert(content_def.name.clone(), content_def);
    }

    v1::test(&auth, &storage, &mut model_map, &mut content_map).await?;
    v2::test(auth, storage, &mut model_map, &mut content_map).await?;

    Ok(())
}
