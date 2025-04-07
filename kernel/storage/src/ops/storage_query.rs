use crate::Core;
use bitcode::{Decode, Encode};
use bytes::{BufMut, Bytes, BytesMut};
use cbwaw::token;
use saferlmdb::ReadTransaction;
use std::collections::BTreeMap;

// TODO: stop using bitcode at some point
// TODO: the structure is simple enough to not
// TODO: need it.
// ?? max response size for each kind is 255
// !! [parent_uuid: 16][kind_count 1]([kind 1][object_count 1]([object_uuid 16][content len][content ..]))
#[derive(Encode, Decode, PartialEq, Debug)]
pub struct QueryResult {
    /// parent_uuid -> kind -> (object_uuid, value)
    pub objects: BTreeMap<[u8; 16], BTreeMap<u8, Vec<([u8; 16], Vec<u8>)>>>,
}

/// [parent][kind count]([kind][opt object cursor])
pub fn req(
    token: &[u8],
    query: Vec<(&[u8; 16], Vec<(u8, Option<&[u8; 16]>)>)>,
) -> Result<Bytes, Box<dyn std::error::Error>> {
    if query.len() > 255 {
        return Err("query cannot contain more than 255 parent keys".into());
    }

    let mut buf = BytesMut::new();

    buf.put(&token[..]);

    for (parent_uuid, kinds) in query {
        buf.put(&parent_uuid[..]);

        if kinds.len() > 128 {
            return Err("cannot have more than 128 kinds".into());
        } else if kinds.len() == 0 {
            return Err("must include at least one kind.".into());
        }

        buf.put_u8(kinds.len() as u8);

        for (kind, object_uuid) in kinds {
            if let Some(obj_cursor) = object_uuid {
                // todo: flip LSB on kind
                buf.put_u8(kind);
                buf.put(&obj_cursor[..]);
            } else {
                buf.put_u8(kind);
            }
        }
    }

    Ok(buf.into())
}

pub fn handle(core: &Core, bytes: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
    let len = bytes.len();
    let mut query_cursor = 73;

    if len < query_cursor {
        return Err("does not include token".into());
    }

    let (_, group_uuid) = token::verify_with_group(1, &bytes[0..query_cursor], core.token_key)?;

    let mut query_result = QueryResult {
        objects: BTreeMap::new(),
    };

    let txn = ReadTransaction::new(core.env.clone())?;
    let access = txn.access();

    let mut object_cursor = txn
        .cursor(core.object_db.clone())
        .expect("failed to create object cursor");

    loop {
        if len == query_cursor {
            break;
        } else if len < query_cursor + 34 {
            return Err(
                "invalid query. queries must include 2 uuids, a kind length and at least one kind."
                    .into(),
            );
        }

        let parent_uuid = &bytes[query_cursor..query_cursor + 16];
        query_cursor += 16;

        let mut kind_count = bytes[query_cursor] as usize;
        query_cursor += 1;

        loop {
            let mut seek_key = [0u8; 33];

            let kind = bytes[query_cursor];
            query_cursor += 1;

            seek_key[0..16].copy_from_slice(&parent_uuid[..]);
            seek_key[16] = kind;

            // todo: check the LSB on kind
            if true {
                let object_uuid = &bytes[query_cursor..query_cursor + 16];
                query_cursor += 16;
                seek_key[17..33].copy_from_slice(&object_uuid[..]);
            }

            let (mut object_key, mut object_value) =
                object_cursor.seek_range_k::<[u8; 33], [u8]>(&access, &seek_key)?;

            loop {
                if object_key[16] != seek_key[16] {
                    break;
                } else {
                    let mut group_rule = [0u8; 33];

                    group_rule[0..16].copy_from_slice(&object_key[17..33]);
                    group_rule[16..32].copy_from_slice(&group_uuid[..]);
                    group_rule[32] = 1;

                    if access
                        .get::<[u8; 33], [u8]>(&core.group_db.clone(), &group_rule)
                        .is_ok()
                    {
                        let object_map = query_result
                            .objects
                            .entry(parent_uuid.try_into().expect("failed to convert"))
                            .or_insert(BTreeMap::new());

                        let nested_object_list = object_map.entry(object_key[16]).or_insert(vec![]);

                        nested_object_list.push((
                            object_key[17..33].try_into().expect("failed to convert"),
                            object_value.to_vec(),
                        ));
                    }
                }

                match object_cursor.next::<[u8; 33], [u8]>(&access) {
                    Ok((k, v)) => {
                        object_key = k;
                        object_value = v;
                    }
                    Err(_) => {
                        break;
                    }
                };
            }

            kind_count -= 1;

            if kind_count <= 0 {
                break;
            }
        }
    }

    let encoded: Vec<u8> = bitcode::encode(&query_result);

    Ok(encoded.into())
}

pub fn decode(bytes: &Bytes) -> QueryResult {
    bitcode::decode(bytes).unwrap()
}
