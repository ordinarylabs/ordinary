use std::net::SocketAddr;
use tokio::net::TcpListener;

use stewball::cbwaw::{DefaultCipherSuite, OsRng, ServerSetup};

use skyhook;

async fn server() -> Result<SocketAddr, Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("0.0.0.0:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let mut rng = OsRng;
    let opaque = ServerSetup::<DefaultCipherSuite>::new(&mut rng);
    let core = stewball::Core::new(opaque)?;

    tokio::spawn(async move {
        skyhook::start(listener, "./", core).await.unwrap();
    });

    Ok(addr)
}

#[tokio::test]
async fn storage_put() -> Result<(), Box<dyn std::error::Error>> {
    let addr = server().await?;

    // register

    // login

    // generate access token from refresh token
    // let access_token = stewball::ops::access_get::new()?;

    // generate put request
    // let storage_put_req = stewball::ops::storage_put::new()?;

    // let client = reqwest::Client::new();

    // let res = client
    //     .put(format!("http://{addr}/"))
    //     .body(storage_put_req)
    //     .send()
    //     .await?
    //     .bytes()
    //     .await?;

    // assert_eq!(&res[..], b"Hello world!");
    Ok(())
}
