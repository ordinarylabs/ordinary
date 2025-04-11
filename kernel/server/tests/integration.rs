use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;

use tokio::net::TcpListener;

use stewball::{
    StorageClient,
    cbwaw::{Auth, AuthClient, DefaultCipherSuite, OsRng, ServerSetup},
    saferlmdb::{self, EnvBuilder},
};

use skyhook;

async fn server() -> Result<SocketAddr, Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("0.0.0.0:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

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

    tokio::spawn(async move {
        skyhook::start(
            listener,
            "./",
            auth,
            storage,
            BTreeMap::new(),
            BTreeMap::new(),
        )
        .await
        .unwrap();
    });

    Ok(addr)
}

#[tokio::test]
async fn all() -> Result<(), Box<dyn std::error::Error>> {
    let addr = server().await?;
    let client = reqwest::Client::new();

    // register

    let (state, reg_start_req) = AuthClient::registration_start_req(b"username", b"password")?;

    let reg_start_res = client
        .put(format!("http://{addr}/registration_start"))
        .body(reg_start_req)
        .send()
        .await?
        .bytes()
        .await?;

    let reg_finish_req =
        AuthClient::registration_finish_req(b"username", b"password", &state, &reg_start_res)?;

    client
        .put(format!("http://{addr}/registration_finish"))
        .body(reg_finish_req)
        .send()
        .await?
        .bytes()
        .await?;

    // login

    let (state, login_start_req) = AuthClient::login_start_req(b"username", b"password")?;
    let login_start_res = client
        .put(format!("http://{addr}/login_start"))
        .body(login_start_req)
        .send()
        .await?
        .bytes()
        .await?;

    let (login_finish_req, session_key) =
        AuthClient::login_finish_req(b"username", b"password", &state, &login_start_res)?;
    let login_finish_res = client
        .put(format!("http://{addr}/login_finish"))
        .body(login_finish_req)
        .send()
        .await?
        .bytes()
        .await?;

    let refresh_token = AuthClient::decrypt_token(login_finish_res, &session_key)?;
    let user_uuid: [u8; 16] = refresh_token[41..57].try_into()?;

    // get GROUP_CREATE access token
    let access_get_req = AuthClient::access_get_req(&refresh_token, 3, None)?;
    let access_token = client
        .put(format!("http://{addr}/access_get"))
        .body(access_get_req)
        .send()
        .await?
        .bytes()
        .await?;

    // create a group
    let group_create_req = AuthClient::group_create_req(&access_token)?;
    let group_create_res = client
        .put(format!("http://{addr}/group_create"))
        .body(group_create_req)
        .send()
        .await?
        .bytes()
        .await?;
    let group_uuid = AuthClient::group_create_res(group_create_res)?;

    // get read/write access token
    let rw_access_get_req = AuthClient::access_get_req(&refresh_token, 0, Some(&group_uuid))?;
    let rw_access_token = client
        .put(format!("http://{addr}/access_get"))
        .body(rw_access_get_req)
        .send()
        .await?
        .bytes()
        .await?;

    // put an object that is a child of your user
    let storage_put_req = StorageClient::put_req(
        &rw_access_token,
        &user_uuid, // user uuid
        1,          // kind
        &[1, 2, 3, 4, 5],
    )?;

    let object_uuid: [u8; 16] = client
        .put(format!("http://{addr}/storage_put"))
        .body(storage_put_req)
        .send()
        .await?
        .bytes()
        .await?
        .to_vec()
        .try_into()
        .expect("failed to convert");

    // assign the user read access to the group
    let group_assign_req = AuthClient::group_assign_req(&rw_access_token, &user_uuid, 1, 0)?;
    client
        .put(format!("http://{addr}/group_assign"))
        .body(group_assign_req)
        .send()
        .await?
        .bytes()
        .await?;

    // get access token for querying
    let read_access_req = AuthClient::access_get_req(&refresh_token, 1, Some(&group_uuid))?;

    let read_access_token = client
        .put(format!("http://{addr}/access_get"))
        .body(read_access_req)
        .send()
        .await?
        .bytes()
        .await?;

    // query your user
    let storage_query_req = StorageClient::query_req(
        &read_access_token,
        vec![(&user_uuid, vec![(1, Some(&object_uuid))])],
    )?;
    let query_result = client
        .put(format!("http://{addr}/storage_query"))
        .body(storage_query_req)
        .send()
        .await?
        .bytes()
        .await?;

    // decode the query result
    let decoded = StorageClient::decode_query(&query_result);

    // check
    let mut check_objects = BTreeMap::new();
    let mut check_object_map = BTreeMap::new();
    let mut check_nested_object_list = vec![];

    check_nested_object_list.push((object_uuid, vec![1, 2, 3, 4, 5]));

    check_object_map.insert(1, check_nested_object_list);
    check_objects.insert(user_uuid, check_object_map);

    assert_eq!(
        decoded,
        stewball::QueryResult {
            objects: check_objects
        }
    );

    let storage_delete_req =
        StorageClient::delete_req(&rw_access_token, &user_uuid, 1, &object_uuid)?;
    client
        .put(format!("http://{addr}/storage_delete"))
        .body(storage_delete_req)
        .send()
        .await?
        .bytes()
        .await?;

    Ok(())
}
