use std::collections::BTreeMap;

use stewball::{
    cbwaw::{DefaultCipherSuite, OsRng, ServerSetup},
    ops,
    ops::storage_query::QueryResult,
    Core,
};

#[test]
fn all() -> Result<(), Box<dyn std::error::Error>> {
    let mut rng = OsRng;
    let opaque = ServerSetup::<DefaultCipherSuite>::new(&mut rng);

    let core = Core::new(opaque)?;

    // registration start
    let (state, req) = ops::registration_start::req(b"username", b"password")?;
    let res = core.registration_start(req)?;

    // registration finish
    let req = ops::registration_finish::req(b"username", b"password", &state, &res)?;
    core.registration_finish(req)?;

    // login start
    let (state, req) = ops::login_start::req(b"username", b"password")?;
    let res = core.login_start(req)?;

    // login finish
    let (req, session_key) = ops::login_finish::req(b"username", b"password", &state, &res)?;
    let res = core.login_finish(req)?;

    let refresh_token = ops::login_finish::res(res, &session_key)?;
    let user_uuid: [u8; 16] = refresh_token[41..57].try_into()?;

    // get GROUP_CREATE access token
    let req = ops::access_get::req(&refresh_token, 3, None)?;
    let access_token = core.access_get(req)?;

    // create a group
    let req = ops::group_create::req(&access_token)?;
    let res = core.group_create(req)?;
    let group_uuid = ops::group_create::res(res)?;

    // get read/write access token
    let req = ops::access_get::req(&refresh_token, 0, Some(&group_uuid))?;
    let rw_access_token = core.access_get(req)?;

    // put an object that is a child of your user
    let req = ops::storage_put::req(
        &rw_access_token,
        &user_uuid, // user uuid
        1,          // kind
        &[1, 2, 3, 4, 5],
    )?;
    let object_uuid: [u8; 16] = core.storage_put(req)?[..]
        .try_into()
        .expect("failed to convert");

    // assign the user read access to the group
    let req = ops::group_assign::req(&rw_access_token, &user_uuid, 1, 0)?;
    core.group_assign(req)?;

    // get access token for querying
    let req = ops::access_get::req(&refresh_token, 1, Some(&group_uuid))?;
    let read_access_token = core.access_get(req)?;

    // query your user
    let req = ops::storage_query::req(
        &read_access_token,
        vec![(&user_uuid, vec![(1, Some(&object_uuid))])],
    )?;
    let query_result = core.storage_query(req)?;

    // decode the query result
    let decoded = ops::storage_query::decode(&query_result);

    // check
    let mut check_objects = BTreeMap::new();
    let mut check_object_map = BTreeMap::new();
    let mut check_nested_object_list = vec![];

    check_nested_object_list.push((object_uuid, vec![1, 2, 3, 4, 5]));

    check_object_map.insert(1, check_nested_object_list);
    check_objects.insert(user_uuid, check_object_map);

    assert_eq!(
        decoded,
        QueryResult {
            objects: check_objects
        }
    );

    let req = ops::storage_delete::req(&rw_access_token, &user_uuid, 1, &object_uuid)?;
    core.storage_delete(req)?;

    Ok(())
}
