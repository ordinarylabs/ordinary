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
        env.clone(),
        opaque,
        AuthConfig {
            name: "test".into(),
            storage_key: [0u8; 32],
            token_hmac_key: b"test",
        },
    )?);

    let storage = Storage::new(
        env,
        auth.clone(),
        [0u8; 32],
        StorageConfig {
            name: "test".into(),
        },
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
    let item_uuid: [u8; 16] = storage.put(req)?[..].try_into().expect("failed to convert");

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
    let query_result = storage.query(req)?;

    // decode the query result
    let decoded = StorageClient::decode_query(&query_result);

    // check
    let mut check_items = BTreeMap::new();
    let mut check_item_map = BTreeMap::new();
    let mut check_nested_item_list = vec![];

    check_nested_item_list.push((item_uuid, vec![1, 2, 3, 4, 5]));

    check_item_map.insert(1, check_nested_item_list);
    check_items.insert(user_uuid, check_item_map);

    assert_eq!(decoded, QueryResult { items: check_items });

    let req = StorageClient::delete_req(&rw_access_token, &user_uuid, 1, &item_uuid)?;
    storage.storage_delete(req)?;

    Ok(())
}
