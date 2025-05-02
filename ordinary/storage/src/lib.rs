use std::sync::Arc;

use saferlmdb::{
    self as lmdb, Database, DatabaseOptions, Environment, ReadTransaction, Stat, WriteTransaction,
    put,
};

use heck::ToPascalCase;
use serde::{Deserialize, Serialize};

pub enum ArtifactKind {
    Template,
    Extension,
}

/// parent_uuid -> kind -> (item_uuid, value)
#[derive(Serialize, Deserialize, PartialEq, Debug)]
pub struct QueryResult(pub Vec<([u8; 16], Vec<(u8, Vec<([u8; 16], Vec<u8>)>)>)>);

impl QueryResult {
    pub fn json(&self) -> Result<String, Box<dyn std::error::Error>> {
        // todo: needs to be enhanced by the config information
        // todo: and uuids should be converted to string representations
        let string = serde_json::to_string(self)?;

        Ok(string)
    }

    pub fn flexbuffer(&self) -> Result<Bytes, Box<dyn std::error::Error>> {
        let mut serializer = flexbuffers::FlexbufferSerializer::new();
        self.serialize(&mut serializer)?;

        Ok(Bytes::copy_from_slice(serializer.view()))
    }

    pub fn from_flexbuffer(bytes: &Bytes) -> Result<QueryResult, Box<dyn std::error::Error>> {
        let r = flexbuffers::Reader::get_root(&bytes[..])?;
        let res = QueryResult::deserialize(r)?;

        Ok(res)
    }
}

pub use bytes;
pub use cbwaw;

use bytes::{BufMut, Bytes, BytesMut};
use cbwaw::Auth;

pub use saferlmdb;
use uuid::Uuid;

#[derive(Deserialize, Serialize, Clone)]
pub enum ModelFieldKind {
    Bool,
    U16,
    U64,
    Bytes,
    String,
    List {
        kind: Box<ModelFieldKind>,
    },
    Object {
        name: String,
        fields: Vec<ModelField>,
    },
}

impl ModelFieldKind {
    pub fn to_stringified_type(&self, prefix: &str) -> (String, Option<(String, Vec<ModelField>)>) {
        match self {
            Self::Bool => ("bool".to_string(), None),
            Self::U16 => ("u16".to_string(), None),
            Self::U64 => ("u64".to_string(), None),
            Self::String => ("String".to_string(), None),
            Self::Bytes => ("Vec<u8>".to_string(), None),
            Self::List { kind } => {
                let (kind, fields) = kind.to_stringified_type(prefix);
                (format!("Vec<{}>", kind), fields)
            }
            Self::Object { name, fields } => {
                let struct_name = format!("{}{}", prefix, name.to_pascal_case());
                (struct_name.clone(), Some((struct_name, fields.clone())))
            }
        }
    }
}

#[derive(Deserialize, Serialize, Clone)]
pub enum ModelRelationship {
    Ref,
    Owns,
    OwnedBy,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct ModelLink {
    pub name: String,
    pub model: String,
    pub rel: ModelRelationship,
    pub limit: usize,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct ModelField {
    pub name: String,
    pub kind: ModelFieldKind,
    pub indexed: Option<bool>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct ModelConfig {
    pub name: String,
    pub fields: Vec<ModelField>,
    pub links: Option<Vec<ModelLink>>,
}

#[derive(Deserialize, Serialize)]
pub struct StorageConfig {
    pub models: Vec<ModelConfig>,
}

/// storage format:
/// key([ grandparent ][ kind ][ parent ]) -> value([ content ])
///                        key([ parent ][ kind ][ child ]) -> value([ content ])
///    
/// each record takes up at least 33 bytes in the storage DB
/// and at least 33 bytes in the permissions DB (minimum of one
/// permission group record for each item in the storage DB).
///
/// max set of distinct "kinds" in an instance/app
/// is 128 (LSB is used for optional cursor flag). a House or Car would
/// be an example of a "kind."
///
/// queries return a max of 255 records for each kind, always ordered by
/// the items' uuid v7s. you can specify a cursor for each kind on a
/// parent, so that you can query starting at item 255+.
pub struct Storage {
    /// DB env
    env: Arc<Environment>,

    /// single record:
    /// key([ grandparent ][ kind ][ parent ]) -> value([ content ])
    ///
    /// parent relationship:
    /// key([ grandparent ][ kind ][ parent ]) -> value([ content ])
    ///                        key([ parent ][ kind ][ child ]) -> value([ content ])
    item_db: Arc<Database<'static>>,
    /// for field indexes
    index_db: Arc<Database<'static>>,

    /// stores static assets to be served by web server
    asset_db: Arc<Database<'static>>,
    /// stores artifacts to be executed by plugin and template tasks
    artifact_db: Arc<Database<'static>>,

    /// used for encryption at rest/server-side encryption
    encryption_key: [u8; 32],

    auth: Arc<Auth>,

    config: StorageConfig,
}

impl Storage {
    pub fn new(
        config: StorageConfig,
        encryption_key: [u8; 32],
        env: Arc<Environment>,
        auth: Arc<Auth>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let item_db = Arc::new(Database::open(
            env.clone(),
            Some("item"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);
        // todo: implement field indexing
        let index_db = Arc::new(Database::open(
            env.clone(),
            Some("index"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        let asset_db = Arc::new(Database::open(
            env.clone(),
            Some("asset"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);
        let artifact_db = Arc::new(Database::open(
            env.clone(),
            Some("artifact"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        Ok(Self {
            env: env.clone(),
            encryption_key,

            item_db,
            index_db,

            asset_db,
            artifact_db,

            auth,
            config,
        })
    }

    pub fn stat(&self) -> Result<Stat, Box<dyn std::error::Error>> {
        let stat = self.env.stat()?;
        return Ok(stat);
    }

    pub fn put_artifact(
        &self,
        pos: u8,
        kind: ArtifactKind,
        content: &[u8],
    ) -> Result<(), Box<dyn std::error::Error>> {
        let txn = WriteTransaction::new(self.env.clone())?;

        let key = match kind {
            ArtifactKind::Extension => [0, pos],
            ArtifactKind::Template => [1, pos],
        };

        {
            let mut access = txn.access();
            access.put(&self.artifact_db, &key, &content[..], put::Flags::empty())?;
        }

        txn.commit()?;

        Ok(())
    }

    pub fn get_artifact(
        &self,
        pos: u8,
        kind: ArtifactKind,
    ) -> Result<Bytes, Box<dyn std::error::Error>> {
        let key = match kind {
            ArtifactKind::Extension => [0, pos],
            ArtifactKind::Template => [1, pos],
        };

        let txn = ReadTransaction::new(self.env.clone())?;

        let access = txn.access();
        let result = access.get(&self.artifact_db, &key)?;

        Ok(Bytes::copy_from_slice(result))
    }

    pub fn del_artifact(
        &self,
        pos: u8,
        kind: ArtifactKind,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let key = match kind {
            ArtifactKind::Extension => [0, pos],
            ArtifactKind::Template => [1, pos],
        };

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();
            access.del_key(&self.artifact_db, &key)?;
        }

        txn.commit()?;

        Ok(())
    }

    pub fn put_asset(&self, loc: &str, asset: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();
            access.put(
                &self.asset_db,
                loc.as_bytes(),
                &asset[..],
                put::Flags::empty(),
            )?;
        }

        txn.commit()?;

        Ok(Bytes::new())
    }

    pub fn get_asset(&self, loc: &str) -> Result<Bytes, Box<dyn std::error::Error>> {
        let txn = ReadTransaction::new(self.env.clone())?;

        let access = txn.access();
        let result = access.get(&self.asset_db, loc.as_bytes())?;

        Ok(Bytes::copy_from_slice(result))
    }

    pub fn del_asset(&self, loc: &str) -> Result<Bytes, Box<dyn std::error::Error>> {
        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();
            access.del_key(&self.asset_db, loc.as_bytes())?;
        }

        txn.commit()?;

        Ok(Bytes::new())
    }

    pub fn create(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        let len = payload.len();

        if len < 73 {
            return Err("req does not include access token".into());
        }

        // todo: shift token validation out to the caller and pass in the group_uuid separately
        let (_, group_uuid) = self.auth.verify_token_with_group(0, &payload[0..73])?;

        let parent_uuid: [u8; 16] = payload[73..89].try_into()?;

        let kind = payload[89];

        let uuid = Uuid::now_v7();
        let item_uuid = *uuid.as_bytes();

        let mut key = [0u8; 33];

        key[0..16].copy_from_slice(&parent_uuid[..]);
        key[16] = kind;
        key[17..33].copy_from_slice(&item_uuid[..]);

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
            self.auth.group_check_w(&access, &group_rule)?;

            // define new read only rule for this item
            group_rule[0..16].copy_from_slice(&item_uuid[..]);
            group_rule[16..32].copy_from_slice(&group_uuid[..]);
            // read
            group_rule[32] = 1;

            // make available to read for anyone in this group
            self.auth.group_put_rule(&mut access, &group_rule)?;

            // TODO: implement configurable server-side encryption.
            // TODO: should default to XChaCha20 on a per-record basis
            // TODO: but be configurable to use AES256 or XChaCha with
            // TODO: with fewer rounds.

            // insert item
            access.put(&self.item_db, &key, &payload[90..], put::Flags::empty())?;
        }

        txn.commit()?;

        Ok(Bytes::copy_from_slice(&item_uuid[..]))
    }

    // todo
    pub fn update(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        Ok(Bytes::new())
    }

    pub fn query(&self, payload: Bytes) -> Result<QueryResult, Box<dyn std::error::Error>> {
        let len = payload.len();
        let mut query_cursor = 73;

        if len < query_cursor {
            return Err("does not include token".into());
        }

        let (_, group_uuid) = self
            .auth
            .verify_token_with_group(1, &payload[0..query_cursor])?;

        // todo: switch to using flexbuffer builder
        let mut parents = vec![];

        let txn = ReadTransaction::new(self.env.clone())?;
        let access = txn.access();

        let mut item_cursor = txn.cursor(self.item_db.clone())?;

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

            let mut kinds = vec![];

            loop {
                let mut seek_key = [0u8; 33];

                let kind = payload[query_cursor];
                query_cursor += 1;

                seek_key[0..16].copy_from_slice(parent_uuid);
                seek_key[16] = kind;

                // todo: check the LSB on kind
                if true {
                    let item_uuid = &payload[query_cursor..query_cursor + 16];
                    query_cursor += 16;
                    seek_key[17..33].copy_from_slice(item_uuid);
                }

                let (mut item_key, mut item_value) =
                    item_cursor.seek_range_k::<[u8; 33], [u8]>(&access, &seek_key)?;

                let mut items = vec![];

                loop {
                    if item_key[16] != seek_key[16] {
                        break;
                    } else {
                        let mut group_rule = [0u8; 33];

                        group_rule[0..16].copy_from_slice(&item_key[17..33]);
                        group_rule[16..32].copy_from_slice(&group_uuid[..]);
                        group_rule[32] = 1;

                        if self.auth.group_check_c(&access, &group_rule).is_ok() {
                            items.push((item_key[17..33].try_into()?, item_value.to_vec()));
                        }
                    }

                    match item_cursor.next::<[u8; 33], [u8]>(&access) {
                        Ok((k, v)) => {
                            item_key = k;
                            item_value = v;
                        }
                        Err(_) => {
                            break;
                        }
                    };
                }

                kinds.push((seek_key[16], items));
                kind_count -= 1;

                if kind_count <= 0 {
                    break;
                }
            }
            parents.push((parent_uuid.try_into()?, kinds));
        }

        Ok(QueryResult(parents))
    }
    pub fn delete(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        let len = payload.len();

        if len < 73 {
            return Err("req does not include access token".into());
        }

        let (_, group_uuid) = self.auth.verify_token_with_group(0, &payload[0..73])?;

        let parent_uuid: [u8; 16] = payload[73..89].try_into()?;
        let kind = payload[89];
        let item_uuid: [u8; 16] = payload[90..106].try_into()?;

        let mut key = [0u8; 33];

        key[0..16].copy_from_slice(&parent_uuid[..]);
        key[16] = kind;
        key[17..33].copy_from_slice(&item_uuid[..]);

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
            self.auth.group_check_w(&access, &group_rule)?;

            // set the base group rule for deletion
            group_rule[0..16].copy_from_slice(&item_uuid[..]);
            group_rule[16..32].copy_from_slice(&group_uuid[..]);

            // read
            group_rule[32] = 1;
            // delete read rule for item
            self.auth.group_del_rule(&mut access, &group_rule)?;

            // read/write
            group_rule[32] = 0;
            // delete read/write rule for item
            match self.auth.group_del_rule(&mut access, &group_rule) {
                Ok(_) => (),
                Err(_) => (),
            };

            // delete item
            access.del_key(&self.item_db, &key)?;
        }

        txn.commit()?;

        Ok(Bytes::new())
    }
}

pub struct StorageClient {}

impl StorageClient {
    /// put[token[action.hmac.exp.user_uuid.group_uuid]parent.kind.item]
    /// - token
    ///     - action: 1 byte
    ///     - hmac: 32 bytes
    ///     - exp: 8 bytes
    ///     - user_uuid: 16 bytes
    ///     - group_uuid: 16 bytes
    /// - h
    ///     - parent: 16 bytes
    ///     - kind: 1 byte (max 128 entities)
    /// - item:
    ///     - item: ..
    pub fn put_req(
        access_token: &[u8],

        parent_uuid: &[u8; 16],
        kind: u8,

        item: &[u8],
    ) -> Result<Bytes, Box<dyn std::error::Error>> {
        let mut buf = BytesMut::new();

        buf.put(&access_token[..]);

        buf.put(&parent_uuid[..]);
        buf.put_u8(kind);

        buf.put(item);

        Ok(buf.into())
    }

    /// [parent][kind count]([kind][opt item cursor])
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

            for (kind, item_uuid) in kinds {
                if let Some(obj_cursor) = item_uuid {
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

    /// delete[token[action.hmac.exp.user_uuid.group_uuid]parent.kind.item]
    /// - token
    ///     - action: 1 byte
    ///     - hmac: 32 bytes
    ///     - exp: 8 bytes
    ///     - user_uuid: 16 bytes
    ///     - group_uuid: 16 bytes
    /// - h
    ///     - parent: 16 bytes
    ///     - kind: 1 byte (max 128 entities)
    /// - item:
    ///     - item: ..
    pub fn delete_req(
        access_token: &[u8],
        parent_uuid: &[u8; 16],
        kind: u8,
        item_uuid: &[u8; 16],
    ) -> Result<Bytes, Box<dyn std::error::Error>> {
        let mut buf = BytesMut::new();

        buf.put(&access_token[..]);

        buf.put(&parent_uuid[..]);
        buf.put_u8(kind);
        buf.put(&item_uuid[..]);

        Ok(buf.into())
    }
}
