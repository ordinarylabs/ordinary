use std::sync::Arc;

use saferlmdb::EnvBuilder;
use stewball::{QueryResult, Storage, StorageClient};

#[test]
fn all() -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all("./store")?;

    let env = Arc::new(unsafe {
        let mut env_builder = EnvBuilder::new().unwrap();
        env_builder.set_maxreaders(126).unwrap();
        env_builder.set_mapsize(10485760).unwrap();
        env_builder.set_maxdbs(9).unwrap();
        env_builder
            .open("./store", saferlmdb::open::Flags::empty(), 0o600)
            .unwrap()
    });

    let storage = Storage::new(vec![], vec![], [0u8; 32], env)?;

    // let user_uuid = [0u8; 16];

    // // put an item that is a child of your user
    // let req = StorageClient::insert_req(
    //     &user_uuid, // user uuid
    //     1,          // kind
    //     &[1, 2, 3, 4, 5],
    // )?;
    // let item_uuid: [u8; 16] = storage.insert(req)?[..]
    //     .try_into()
    //     .expect("failed to convert");

    // // query your user
    // let req = StorageClient::query_req(vec![(&user_uuid, vec![(1, Some(&item_uuid))])])?;
    // let query_result = storage.query(req)?.flexbuffer()?;

    // // decode the query result
    // let decoded = QueryResult::from_flexbuffer(&query_result)?;

    // // check
    // let mut check_items = vec![];
    // let mut check_item_vec = vec![];
    // let mut check_nested_item_list = vec![];

    // check_nested_item_list.push((item_uuid, vec![1, 2, 3, 4, 5]));

    // check_item_vec.push((1, check_nested_item_list));
    // check_items.push((user_uuid, check_item_vec));

    // assert_eq!(decoded, QueryResult(check_items));

    // let req = StorageClient::delete_req(&user_uuid, 1, &item_uuid)?;
    // storage.delete(req)?;

    Ok(())
}
