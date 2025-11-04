use std::{collections::BTreeMap, path::Path, sync::Arc};

use configinator::{IntegrationConfig, IntegrationProtocol};
use gobetween::Integration;
use notatype::Kind;
use stewball::{
    Storage,
    saferlmdb::{self, EnvBuilder},
};

#[test]
fn integration() -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all("./store")?;

    let env = Arc::new(unsafe {
        let mut env_builder = EnvBuilder::new().unwrap();
        env_builder.set_maxreaders(126).unwrap();
        env_builder.set_mapsize(16384 * 2560).unwrap();
        env_builder.set_maxdbs(13).unwrap();
        env_builder
            .open("./store", saferlmdb::open::Flags::empty(), 0o600)
            .unwrap()
    });

    let storage = Storage::new(
        vec![],
        vec![],
        [0u8; 32],
        env,
        &Path::new("store").join("search"),
        false,
    )?;

    let integration = Integration::new(
        IntegrationConfig {
            idx: 0,
            name: "test".into(),
            protocol: IntegrationProtocol::Http {
                method: "GET".into(),
                headers: vec![],
                send_encoding: configinator::IntegrationProtocolHttpEncoding::Json,
                recv_encoding: configinator::IntegrationProtocolHttpEncoding::Json,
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
        },
        Arc::new(storage),
        &BTreeMap::new(),
    )?;

    let mut send_builder = flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
    let mut send_builder_vec = send_builder.start_vector();

    send_builder_vec.push("one");
    send_builder_vec.push("two");
    send_builder_vec.push("three");

    send_builder_vec.end_vector();

    integration.invoke(send_builder.view())?;

    Ok(())
}
