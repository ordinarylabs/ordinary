use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;

use stewball::cbwaw::{Auth, DefaultCipherSuite, OsRng, ServerSetup};
use stewball::saferlmdb::{self, EnvBuilder};

use std::collections::BTreeMap;
use std::sync::Arc;
use tokio::net::TcpListener;

// TODO: implement more seriously, and pass in only
// TODO: the config so that it can be parsed as toml
async fn app(name: String, port: String) -> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind(format!("0.0.0.0:{port}")).await.unwrap();

    let mut rng = OsRng;
    let opaque = ServerSetup::<DefaultCipherSuite>::new(&mut rng);

    std::fs::create_dir_all(format!("./{name}"))?;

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

#[axum::debug_handler]
pub async fn spawn(State(state): State<crate::KernelState>, body: Bytes) -> impl IntoResponse {
    // ?? determine whether a tokio spawn is sufficient
    // ?? or if a whole new tokio context should be created
    // ?? on a brand new thread (suspecting new thread will be necessary)

    // !! probs want to use message passing with the `flume`
    // !! crate to spawn new threads back up in `main()` and
    // !! for stat checks across threads and other "check" cmds

    (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new())
}
