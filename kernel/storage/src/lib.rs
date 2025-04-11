use std::collections::BTreeMap;
use std::sync::Arc;

use saferlmdb::{
    self as lmdb, Database, DatabaseOptions, Environment, ReadTransaction, Stat, WriteTransaction,
    put,
};

use bitcode::{Decode, Encode};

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

pub use bytes;
pub use cbwaw;

use bytes::{BufMut, Bytes, BytesMut};
use cbwaw::Auth;

pub use saferlmdb;
use uuid::Uuid;

/// storage format:
/// key([ grandparent ][ kind ][ parent ]) -> value([ content ])
///                        key([ parent ][ kind ][ child ]) -> value([ content ])
///    
/// each record takes up at least 33 bytes in the storage DB
/// and at least 33 bytes in the permissions DB (minimum of one
/// permission group record for each object in the storage DB).
///
/// max set of distinct "kinds" in an instance/app
/// is 128 (LSB is used for optional cursor flag). a House or Car would
/// be an example of a "kind."
///
/// queries return a max of 255 records for each kind, always ordered by
/// the objects' uuid v7s. you can specify a cursor for each kind on a
/// parent, so that you can query starting at item 255+.
#[derive(Clone)]
pub struct Storage {
    /// DB env
    env: Arc<Environment>,

    /// single record:
    /// key([ grandparent ][ kind ][ parent ]) -> value([ content ])
    ///
    /// parent relationship:
    /// key([ grandparent ][ kind ][ parent ]) -> value([ content ])
    ///                        key([ parent ][ kind ][ child ]) -> value([ content ])
    object_db: Arc<Database<'static>>,

    auth: Auth,
}

impl Storage {
    pub fn new(env: Arc<Environment>, auth: Auth) -> Result<Self, Box<dyn std::error::Error>> {
        let object_db = Arc::new(Database::open(
            env.clone(),
            Some("object"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        Ok(Self {
            env: env.clone(),
            object_db,
            auth,
        })
    }

    pub fn stat(&self) -> Result<Stat, Box<dyn std::error::Error>> {
        let stat = self.env.stat()?;
        return Ok(stat);
    }

    // storage
    pub fn put(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        let len = payload.len();

        if len < 73 {
            return Err("req does not include access token".into());
        }

        let (_, group_uuid) = self.auth.verify_token_with_group(0, &payload[0..73])?;

        let parent_uuid: [u8; 16] = payload[73..89].try_into()?;

        let kind = payload[89];

        let uuid = Uuid::now_v7();
        let object_uuid = *uuid.as_bytes();

        let mut key = [0u8; 33];

        key[0..16].copy_from_slice(&parent_uuid[..]);
        key[16] = kind;
        key[17..33].copy_from_slice(&object_uuid[..]);

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();

            let mut group_rule: [u8; 33] = [0u8; 33];

            // setting values for access check
            group_rule[0..16].copy_from_slice(&parent_uuid[..]);
            group_rule[16..32].copy_from_slice(&group_uuid[..]);
            // read/write
            group_rule[32] = 0;

            // check the parent group for read/write permission
            access.get::<[u8; 33], [u8]>(&self.auth.group_db.clone(), &group_rule)?;

            // define new read only rule for this object
            group_rule[0..16].copy_from_slice(&object_uuid[..]);
            group_rule[16..32].copy_from_slice(&group_uuid[..]);
            // read
            group_rule[32] = 1;

            // make available to read for anyone in this group
            access.put::<[u8; 33], [u8]>(
                &self.auth.group_db,
                &group_rule,
                &[],
                put::Flags::empty(),
            )?;

            // insert object
            access.put(&self.object_db, &key, &payload[90..], put::Flags::empty())?;
        }

        txn.commit()?;

        Ok(Bytes::copy_from_slice(&object_uuid[..]))
    }

    pub fn query(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        let len = payload.len();
        let mut query_cursor = 73;

        if len < query_cursor {
            return Err("does not include token".into());
        }

        let (_, group_uuid) = self
            .auth
            .verify_token_with_group(1, &payload[0..query_cursor])?;

        let mut query_result = QueryResult {
            objects: BTreeMap::new(),
        };

        let txn = ReadTransaction::new(self.env.clone())?;
        let access = txn.access();

        let mut object_cursor = txn
            .cursor(self.object_db.clone())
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

            let parent_uuid = &payload[query_cursor..query_cursor + 16];
            query_cursor += 16;

            let mut kind_count = payload[query_cursor] as usize;
            query_cursor += 1;

            loop {
                let mut seek_key = [0u8; 33];

                let kind = payload[query_cursor];
                query_cursor += 1;

                seek_key[0..16].copy_from_slice(&parent_uuid[..]);
                seek_key[16] = kind;

                // todo: check the LSB on kind
                if true {
                    let object_uuid = &payload[query_cursor..query_cursor + 16];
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
                            .get::<[u8; 33], [u8]>(&self.auth.group_db.clone(), &group_rule)
                            .is_ok()
                        {
                            let object_map = query_result
                                .objects
                                .entry(parent_uuid.try_into().expect("failed to convert"))
                                .or_insert(BTreeMap::new());

                            let nested_object_list =
                                object_map.entry(object_key[16]).or_insert(vec![]);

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
    pub fn storage_delete(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        let len = payload.len();

        if len < 73 {
            return Err("req does not include access token".into());
        }

        let (_, group_uuid) = self.auth.verify_token_with_group(0, &payload[0..73])?;

        let parent_uuid: [u8; 16] = payload[73..89].try_into()?;
        let kind = payload[89];
        let object_uuid: [u8; 16] = payload[90..106].try_into()?;

        let mut key = [0u8; 33];

        key[0..16].copy_from_slice(&parent_uuid[..]);
        key[16] = kind;
        key[17..33].copy_from_slice(&object_uuid[..]);

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();

            let mut group_rule: [u8; 33] = [0u8; 33];

            // setting values for access check
            group_rule[0..16].copy_from_slice(&parent_uuid[..]);
            group_rule[16..32].copy_from_slice(&group_uuid[..]);
            // read/write
            group_rule[32] = 0;

            // check the parent group for read/write permission
            access.get::<[u8; 33], [u8]>(&self.auth.group_db.clone(), &group_rule)?;

            // set the base group rule for deletion
            group_rule[0..16].copy_from_slice(&object_uuid[..]);
            group_rule[16..32].copy_from_slice(&group_uuid[..]);

            // read
            group_rule[32] = 1;
            // delete read rule for object
            access.del_key(&self.auth.group_db, &group_rule)?;

            // read/write
            group_rule[32] = 0;
            // delete read/write rule for object
            match access.del_key(&self.auth.group_db, &group_rule) {
                Ok(_) => (),
                Err(_) => (),
            };

            // delete object
            access.del_key(&self.object_db, &key)?;
        }

        txn.commit()?;

        Ok(Bytes::new())
    }
}

pub struct StorageClient {}

impl StorageClient {
    /// put[token[action.hmac.exp.user_uuid.group_uuid]parent.kind.object]
    /// - token
    ///     - action: 1 byte
    ///     - hmac: 32 bytes
    ///     - exp: 8 bytes
    ///     - user_uuid: 16 bytes
    ///     - group_uuid: 16 bytes
    /// - h
    ///     - parent: 16 bytes
    ///     - kind: 1 byte (max 128 entities)
    /// - object:
    ///     - object: ..
    pub fn put_req(
        access_token: &[u8],

        parent_uuid: &[u8; 16],
        kind: u8,

        object: &[u8],
    ) -> Result<Bytes, Box<dyn std::error::Error>> {
        let mut buf = BytesMut::new();

        buf.put(&access_token[..]);

        buf.put(&parent_uuid[..]);
        buf.put_u8(kind);

        buf.put(object);

        Ok(buf.into())
    }

    /// [parent][kind count]([kind][opt object cursor])
    pub fn query_req(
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

    pub fn decode_query(bytes: &Bytes) -> QueryResult {
        bitcode::decode(bytes).unwrap()
    }

    /// delete[token[action.hmac.exp.user_uuid.group_uuid]parent.kind.object]
    /// - token
    ///     - action: 1 byte
    ///     - hmac: 32 bytes
    ///     - exp: 8 bytes
    ///     - user_uuid: 16 bytes
    ///     - group_uuid: 16 bytes
    /// - h
    ///     - parent: 16 bytes
    ///     - kind: 1 byte (max 128 entities)
    /// - object:
    ///     - object: ..
    pub fn delete_req(
        access_token: &[u8],
        parent_uuid: &[u8; 16],
        kind: u8,
        object_uuid: &[u8; 16],
    ) -> Result<Bytes, Box<dyn std::error::Error>> {
        let mut buf = BytesMut::new();

        buf.put(&access_token[..]);

        buf.put(&parent_uuid[..]);
        buf.put_u8(kind);
        buf.put(&object_uuid[..]);

        Ok(buf.into())
    }
}
