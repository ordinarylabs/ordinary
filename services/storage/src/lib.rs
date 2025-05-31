use std::{
    collections::{BTreeMap, BTreeSet}, str::FromStr, sync::Arc
};

use configinator::{ContentDefinition, ModelConfig, UuidVersion};
use notatype::{ContentObject, Kind, json_to_flexbuffer_vec};
use saferlmdb::{
    self as lmdb, Database, DatabaseOptions, Environment, ReadTransaction, Stat, WriteTransaction,
    put,
};

use serde::{Deserialize, Serialize};

pub enum ArtifactKind {
    Template,
    Action,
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
use bytes::{BufMut, Bytes, BytesMut};

pub use saferlmdb;
use uuid::Uuid;

/// storage format:
/// key([ grandparent ][ kind ][ parent ]) -> value([ content ])
///                        key([ parent ][ kind ][ child ]) -> value([ content ])
///    
/// each record takes up at least 33 bytes for the key in the storage DB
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
    ///
    /// key([model_idx][field_idx][indexed_value]) -> value([parent_uuid][kind][child_uuid])
    index_db: Arc<Database<'static>>,

    /// stores static assets to be served by web server
    asset_db: Arc<Database<'static>>,
    /// stores artifacts to be executed by plugin and template tasks
    artifact_db: Arc<Database<'static>>,
    /// stores the content to be piped into template renderers
    ///
    /// key([definition_idx][field_idx][indexed_value]) -> value([flexbuffer_bytes])
    content_db: Arc<Database<'static>>,

    /// used for encryption at rest/server-side encryption
    encryption_key: [u8; 32],

    model_configs: BTreeMap<u8, ModelConfig>,
    content_defs: BTreeMap<String, ContentDefinition>,
}

impl Storage {
    pub fn new(
        model_configs: Vec<ModelConfig>,
        content_defs: Vec<ContentDefinition>,
        encryption_key: [u8; 32],
        env: Arc<Environment>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        // ?? should probably have an "item_db" and a "child_db"
        // !! item_db has 16 byte UUID keys, child_db has 33 byte
        // !! (parent_uuid + rel_idx + self_uuid) key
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

        // when search index is introduced: lmdb::db::Flags::DUPSORT | lmdb::db::Flags::DUPFIXED | lmdb::db::Flags::CREATE,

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
        let content_db = Arc::new(Database::open(
            env.clone(),
            Some("content"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        let mut model_config_map = BTreeMap::new();

        for config in model_configs {
            model_config_map.insert(config.idx, config);
        }

        let mut content_def_map = BTreeMap::new();

        for def in content_defs {
            content_def_map.insert(def.name.clone(), def);
        }

        Ok(Self {
            env: env.clone(),

            // todo: KDF the encryption key for storage use,
            // todo: and for each model (this way if a hostile
            // todo: action was somehow able to determine the key
            // todo: for a given model it has access to, it could not for
            // todo: all other models).
            encryption_key,

            item_db,
            index_db,

            asset_db,
            artifact_db,
            content_db,

            model_configs: model_config_map,
            content_defs: content_def_map,
        })
    }

    pub fn stat(&self) -> Result<Stat, Box<dyn std::error::Error>> {
        let stat = self.env.stat()?;
        return Ok(stat);
    }

    pub fn update_content(
        &self,
        objects: Vec<ContentObject>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let txn = WriteTransaction::new(self.env.clone())?;
        
        {
            let mut access = txn.access();
            let mut object_cursor = txn.cursor(self.content_db.clone())?;
            
            let mut del_keys = vec![];
            
            loop {
                if let Ok((k, _)) = object_cursor.get_current::<[u8], [u8]>(&access) {
                    del_keys.push(k.to_vec());
                }

                if object_cursor.next::<[u8], [u8]>(&access).is_err() {
                    break;
                }
            }
            
            for del_key in del_keys {
                access.del_key(&self.content_db, &del_key)?;
            }
            
            for object in objects {
                let mut keys = BTreeSet::new();
                let mut real_fields_map = BTreeMap::new();

                for field in &object.fields {
                    real_fields_map.insert(field.name.clone(), &field.value);
                }

                let mut field_name_map = BTreeMap::new();

                if let Some(content_def) = self.content_defs.get(&object.instance_of) {
                    for field in &content_def.fields {
                        field_name_map.insert(&field.name, (field.idx, field.kind.clone()));

                        if field.indexed.is_some() && field.indexed.unwrap() == true {
                            if let Some(real_field_value) = real_fields_map.get(&field.name) {
                                match field.kind {
                                    Kind::String => {
                                        if let Some(value) = real_field_value.as_str() {
                                            let mut key = vec![content_def.idx, field.idx];
                                            key.extend_from_slice(value.as_bytes());

                                            if keys.get(&key).is_some() {
                                                return Err(format!(
                                                    "duplicate index value '{}' for definition '{}' on field '{}'", 
                                                    value, 
                                                    content_def.name, 
                                                    field.name
                                                ).into());
                                            }

                                            keys.insert(key);
                                        }
                                    }
                                    Kind::Uuid => {
                                        if let Some(value) = real_field_value.as_str() {
                                            let uuid = uuid::Uuid::from_str(value)?;

                                            let mut key = vec![content_def.idx, field.idx];
                                            key.extend_from_slice(uuid.as_bytes());

                                            if keys.get(&key).is_some() {
                                                return Err(format!(
                                                    "duplicate index value '{}' for definition '{}' on field '{}'", 
                                                    value, 
                                                    content_def.name, 
                                                    field.name
                                                ).into());
                                            }


                                            keys.insert(key);
                                        }
                                    }
                                    _ => {
                                        return Err("cannot index on type non-uuid/string types".into());
                                    }
                                }
                            }
                        }
                    }
                }

                let mut sorted_fields = object.fields.clone();

                sorted_fields.sort_by(|a, b| {
                    if let Some((idx1, _)) = field_name_map.get(&a.name) {
                        if let Some((idx2, _)) = field_name_map.get(&b.name) {
                            idx1.cmp(&idx2)
                        } else {
                            0.cmp(&0)
                        }
                    } else {
                        0.cmp(&0)
                    }
                });

                let mut object_builder = flexbuffers::Builder::default();
                let mut object_vector = object_builder.start_vector();

                for field in sorted_fields {
                    if let Some((_, kind)) = field_name_map.get(&field.name) {
                        json_to_flexbuffer_vec(kind, &field.value, &mut object_vector)?;
                    }
                }

                object_vector.end_vector();

                for key in keys {
                    access.put(
                        &self.content_db,
                        &key,
                        object_builder.view(),
                        put::Flags::empty(),
                    )?;
                }
            }
        }

        txn.commit()?;

        Ok(())
    }

    pub fn get_content_object(
        &self,
        def_idx: &u8,
        field_idx: &u8,
        field_value: &[u8],
    ) -> Result<Bytes, Box<dyn std::error::Error>> {
        let mut key = vec![*def_idx, *field_idx];
        key.extend_from_slice(field_value);

        let txn = ReadTransaction::new(self.env.clone())?;

        let access = txn.access();
        let result = access.get(&self.content_db, &key)?;

        Ok(Bytes::copy_from_slice(result))
    }

    pub fn get_content_objects(&self, def_idx: &u8) -> Result<Bytes, Box<dyn std::error::Error>> {
        let mut objects_builder = flexbuffers::Builder::default();
        let mut objects_vector = objects_builder.start_vector();

        let txn = ReadTransaction::new(self.env.clone())?;
        let access = txn.access();

        let mut object_cursor = txn.cursor(self.content_db.clone())?;

        let (_, v) = object_cursor.seek_range_k::<[u8], [u8]>(&access, &[*def_idx])?;

        objects_vector.push(v);

        loop {
            if let Ok((k, v)) = object_cursor.next::<[u8], [u8]>(&access) {
                if &k[0] == def_idx {
                    objects_vector.push(v);
                } else {
                    break;
                }
            } else {
                break;
            }
        }

        objects_vector.end_vector();

        Ok(Bytes::copy_from_slice(objects_builder.view()))
    }

    pub fn put_artifact(
        &self,
        pos: u8,
        kind: ArtifactKind,
        content: &[u8],
    ) -> Result<(), Box<dyn std::error::Error>> {
        let txn = WriteTransaction::new(self.env.clone())?;

        let key = match kind {
            ArtifactKind::Action => [0, pos],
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
            ArtifactKind::Action => [0, pos],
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
            ArtifactKind::Action => [0, pos],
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

    pub fn insert(&self, model_idx: u8, payload: &[u8]) -> Result<[u8; 16], Box<dyn std::error::Error>> {
        if let Some(model) = self.model_configs.get(&model_idx) {
            // todo: validate payload against model config

            let uuid = match &model.uuid {
                Some(uuid_version) => {
                    match  uuid_version {
                        UuidVersion::V4 => {
                            let uuid = Uuid::new_v4();
                            *uuid.as_bytes()
                        }
                        UuidVersion::V7 => {
                            let uuid = Uuid::now_v7();
                            *uuid.as_bytes()
                        }
                    }
                }
                None => {
                    let uuid = Uuid::new_v4();
                    *uuid.as_bytes()
                }
            };


            let txn = WriteTransaction::new(self.env.clone())?;

            {
                let mut access = txn.access();
                access.put(&self.item_db, &uuid, payload, put::Flags::empty())?;
            }

            txn.commit()?;

            Ok(uuid)
        } else {
            Err("no model at that index".into())
        }
    }

    pub fn insert_child(&self, parent_idx: u8, parent_uuid: &[u8], child_idx: u8, payload: &[u8]) -> Result<[u8; 16], Box<dyn std::error::Error>> {
        if let Some(model) = self.model_configs.get(&parent_idx) {
            // todo: validate payload against model config

            let uuid = match &model.uuid {
                Some(uuid_version) => {
                    match  uuid_version {
                        UuidVersion::V4 => {
                            let uuid = Uuid::new_v4();
                            *uuid.as_bytes()
                        }
                        UuidVersion::V7 => {
                            let uuid = Uuid::now_v7();
                            *uuid.as_bytes()
                        }
                    }
                }
                None => {
                    let uuid = Uuid::new_v4();
                    *uuid.as_bytes()
                }
            };

            let mut key = [0u8; 33];

            key[0] = parent_idx;
            key[1..17].copy_from_slice(parent_uuid);
            key[17] = child_idx;
            key[18..34].copy_from_slice(&uuid[..]);



            let txn = WriteTransaction::new(self.env.clone())?;

            {
                let mut access = txn.access();
                access.put(&self.item_db, &key, payload, put::Flags::empty())?;
            }

            txn.commit()?;

            Ok(uuid)
        } else {
            Err("no model at that index".into())
        }
    }

    pub fn update(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        let len = payload.len();

        if len < 33 {
            return Err("does not include parent, kind and item".into());
        }

        let key: [u8; 33] = payload[0..33].try_into()?;

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();
            access.put(&self.item_db, &key, &payload[34..], put::Flags::empty())?;
        }

        txn.commit()?;

        Ok(Bytes::new())
    }

    pub fn get(
        &self,
        kind: &u8,
        field_idx: Option<&u8>,
        key_or_idx_value: &[u8],
    ) -> Result<Bytes, Box<dyn std::error::Error>> {
        let txn = ReadTransaction::new(self.env.clone())?;
        let access = txn.access();

        let key = if let Some(field_idx) = field_idx {
            // todo: use a ByteMut
            let mut index_lookup = vec![*kind, *field_idx];
            index_lookup.extend_from_slice(key_or_idx_value);
    
            access.get::<[u8], [u8]>(&self.index_db, &index_lookup)?
        } else {
            key_or_idx_value
        };

        // ?? eventually this will need to return all of the linked items
        // ?? if it has any links. this may be a situation where we accept
        // ?? a follow-up query is necessary for nested objects? or we just
        // ?? nest them under into a flexbuffer vector.
        let item = access.get::<[u8], [u8]>(&self.item_db, key)?;

        Ok(Bytes::copy_from_slice(item))
    }

    pub fn query(&self, payload: Bytes) -> Result<QueryResult, Box<dyn std::error::Error>> {
        let len = payload.len();
        let mut query_cursor = 0;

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
                        items.push((item_key[17..33].try_into()?, item_value.to_vec()));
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

        if len < 33 {
            return Err("does not include parent, kind and item".into());
        }

        let key: [u8; 33] = payload[0..33].try_into()?;

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();
            access.del_key(&self.item_db, &key)?;
        }

        txn.commit()?;

        Ok(Bytes::new())
    }
}

pub struct StorageClient {}

impl StorageClient {
    pub fn insert_req(
        parent_uuid: &[u8; 16],
        kind: u8,
        item: &[u8],
    ) -> Result<Bytes, Box<dyn std::error::Error>> {
        let mut buf = BytesMut::new();

        buf.put(&parent_uuid[..]);
        buf.put_u8(kind);

        buf.put(item);

        Ok(buf.into())
    }

    pub fn update_req(
        parent_uuid: &[u8; 16],
        kind: u8,
        item_uuid: &[u8; 16],
        item: &[u8],
    ) -> Result<Bytes, Box<dyn std::error::Error>> {
        let mut buf = BytesMut::new();

        buf.put(&parent_uuid[..]);
        buf.put_u8(kind);
        buf.put(&item_uuid[..]);

        buf.put(item);

        Ok(buf.into())
    }

    pub fn query_req(
        query: Vec<(&[u8; 16], Vec<(u8, Option<&[u8; 16]>)>)>,
    ) -> Result<Bytes, Box<dyn std::error::Error>> {
        if query.len() > 255 {
            return Err("query cannot contain more than 255 parent keys".into());
        }

        let mut buf = BytesMut::new();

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

    pub fn delete_req(
        parent_uuid: &[u8; 16],
        kind: u8,
        item_uuid: &[u8; 16],
    ) -> Result<Bytes, Box<dyn std::error::Error>> {
        let mut buf = BytesMut::new();

        buf.put(&parent_uuid[..]);
        buf.put_u8(kind);
        buf.put(&item_uuid[..]);

        Ok(buf.into())
    }
}
