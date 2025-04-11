use std::collections::BTreeMap;
use std::sync::Arc;
use tokio::net::TcpListener;

use stewball::cbwaw::{Auth, DefaultCipherSuite, OsRng, ServerSetup};
use stewball::saferlmdb::{self, EnvBuilder};

use skyhook;

pub async fn start() -> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("0.0.0.0:8080").await.unwrap();

    let mut rng = OsRng;
    let opaque = ServerSetup::<DefaultCipherSuite>::new(&mut rng);

    std::fs::create_dir_all("./store")?;

    let env = Arc::new(unsafe {
        let mut env_builder = EnvBuilder::new().unwrap();
        env_builder.set_maxreaders(126).unwrap();
        env_builder.set_mapsize(10485760).unwrap();
        env_builder.set_maxdbs(6).unwrap();
        env_builder
            .open("./store", saferlmdb::open::Flags::empty(), 0o600)
            .unwrap()
    });

    let auth = Auth::new(env.clone(), opaque, b"TODO: replace")?;

    let storage = stewball::Storage::new(env, auth.clone())?;

    println!("ordinary server is listening on 0.0.0.0:8080");
    skyhook::start(
        listener,
        "./",
        auth,
        storage,
        BTreeMap::new(),
        BTreeMap::new(),
    )
    .await?;

    Ok(())
}
