use std::collections::BTreeMap;
use std::sync::Arc;

use saferlmdb::EnvBuilder;

use cbwaw::{Auth, AuthClient, AuthConfig};
use stewball::{
    QueryResult, Storage, StorageClient, StorageConfig,
    cbwaw::{DefaultCipherSuite, OsRng, ServerSetup},
};

#[test]
fn all() -> Result<(), Box<dyn std::error::Error>> {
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

    let auth = Arc::new(Auth::new(
        "test".into(),
        AuthConfig {},
        b"test",
        [0u8; 32],
        env.clone(),
        opaque,
    )?);

    let storage = Storage::new(
        "example.com".into(),
        StorageConfig { models: vec![] },
        [0u8; 32],
        env,
        auth.clone(),
    )?;

    // registration start
    let (state, req) = AuthClient::registration_start_req(b"username", b"password")?;
    let res = auth.registration_start(req)?;

    // registration finish
    let (private_key, req) =
        AuthClient::registration_finish_req(b"username", b"password", &state, &res)?;
    let res = auth.registration_finish(req)?;

    let (mfa_code, _) =
        AuthClient::decrypt_totp_mfa(res, private_key, "test".into(), "username".into())?;

    // login start
    let (state, req) = AuthClient::login_start_req(b"username", b"password")?;
    let res = auth.login_start(req)?;

    // login finish
    let (req, session_key) =
        AuthClient::login_finish_req(b"username", b"password", mfa_code, &state, &res)?;
    let res = auth.login_finish(req)?;

    let refresh_token = AuthClient::decrypt_token(res, &session_key)?;
    let user_uuid: [u8; 16] = refresh_token[41..57].try_into()?;

    // get GROUP_CREATE access token
    let req = AuthClient::access_get_req(&refresh_token, 3, None)?;
    let access_token = auth.access_get(req)?;

    // create a group
    let req = AuthClient::group_create_req(&access_token)?;
    let res = auth.group_create(req)?;
    let group_uuid = AuthClient::group_create_res(res)?;

    // get read/write access token
    let req = AuthClient::access_get_req(&refresh_token, 0, Some(&group_uuid))?;
    let rw_access_token = auth.access_get(req)?;

    // put an item that is a child of your user
    let req = StorageClient::put_req(
        &rw_access_token,
        &user_uuid, // user uuid
        1,          // kind
        &[1, 2, 3, 4, 5],
    )?;
    let item_uuid: [u8; 16] = storage.create(req)?[..]
        .try_into()
        .expect("failed to convert");

    // assign the user read access to the group
    let req = AuthClient::group_assign_req(&rw_access_token, &user_uuid, 1, 0)?;
    auth.group_assign(req)?;

    // get access token for querying
    let req = AuthClient::access_get_req(&refresh_token, 1, Some(&group_uuid))?;
    let read_access_token = auth.access_get(req)?;

    // query your user
    let req = StorageClient::query_req(
        &read_access_token,
        vec![(&user_uuid, vec![(1, Some(&item_uuid))])],
    )?;
    let query_result = storage.query(req)?.flexbuffer()?;

    // decode the query result
    let decoded = QueryResult::from_flexbuffer(&query_result)?;

    // check
    let mut check_items = vec![];
    let mut check_item_vec = vec![];
    let mut check_nested_item_list = vec![];

    check_nested_item_list.push((item_uuid, vec![1, 2, 3, 4, 5]));

    check_item_vec.push((1, check_nested_item_list));
    check_items.push((user_uuid, check_item_vec));

    assert_eq!(decoded, QueryResult(check_items));

    let req = StorageClient::delete_req(&rw_access_token, &user_uuid, 1, &item_uuid)?;
    storage.delete(req)?;

    Ok(())
}
