use std::{error::Error, path::Path, str::FromStr, sync::Arc};

use hashbrown::{HashMap, HashSet};

use chacha20poly1305::{
    AeadCore, KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, OsRng},
};
use configinator::{ContentDefinition, ModelConfig, UuidVersion};
use flexbuffers::Reader;
use notatype::{ContentObject, Field, Kind, TimeUnit, json_to_flexbuffer_vec};
use parking_lot::Mutex;
use saferlmdb::{
    self as lmdb, ConstAccessor, Database, DatabaseOptions, Environment, ReadTransaction, Stat,
    WriteAccessor, WriteTransaction, put,
};

pub use bytes;
use bytes::{BufMut, Bytes, BytesMut};

pub use saferlmdb;
use serde_json::Value;
use tantivy::{
    Index, IndexWriter, TantivyDocument, Term,
    collector::TopDocs,
    directory::MmapDirectory,
    query::FuzzyTermQuery,
    schema::{FAST, INDEXED, STORED, Schema, SchemaBuilder, TEXT, Value as TantivyValue},
};
use tracing::{Level, instrument};
use uuid::Uuid;

fn build_schema_for_fields(
    builder: &mut SchemaBuilder,
    fields: &Vec<Field>,
    is_model: bool,
) -> bool {
    let mut has_searchable = false;
    let mut first_content_indexed = None;

    for field in fields {
        if !is_model && first_content_indexed.is_none() {
            if field.indexed == Some(true) {
                first_content_indexed = Some(field.idx);
            }
        }

        if field.searchable == Some(true) {
            tracing::warn!(?field);
            has_searchable = true;

            match &field.kind {
                Kind::Bool => {
                    builder.add_bool_field(&field.idx.to_string(), INDEXED);
                }
                Kind::F32 | Kind::F64 => {
                    builder.add_f64_field(&field.idx.to_string(), INDEXED);
                }
                Kind::U8 | Kind::U16 | Kind::U32 | Kind::U64 => {
                    builder.add_u64_field(&field.idx.to_string(), INDEXED);
                }
                Kind::I8 | Kind::I16 | Kind::I32 | Kind::I64 => {
                    builder.add_i64_field(&field.idx.to_string(), INDEXED);
                }
                Kind::String | Kind::Markdown | Kind::Url => {
                    builder.add_text_field(&field.idx.to_string(), TEXT);
                }
                Kind::Json => {
                    builder.add_json_field(&field.idx.to_string(), TEXT);
                }
                Kind::Timestamp { unit } => match unit {
                    TimeUnit::Seconds => {
                        builder.add_i64_field(&field.idx.to_string(), INDEXED);
                    }
                },
                _ => {
                    tracing::error!("kind '{:?}' is not currently searchable", field.kind);
                }
            }
        }
    }

    if has_searchable {
        if is_model {
            // stores the auto-incrementing int
            builder.add_bytes_field("0", FAST | STORED);
        } else {
            if let Some(idx) = first_content_indexed {
                // store first content index
                builder.add_bytes_field(&idx.to_string(), FAST | STORED);
            }
        }
    }

    return has_searchable;
}

fn add_field_to_doc_flexbuffer(
    doc: &mut TantivyDocument,
    field: &Field,
    tantivy_field: tantivy::schema::Field,
    reader: &Reader<&[u8]>,
) {
    match &field.kind {
        Kind::Uuid => {
            doc.add_bytes(
                tantivy_field,
                &reader
                    .as_vector()
                    .iter()
                    .map(|v| v.as_u8())
                    .collect::<smallvec::SmallVec<[u8; 16]>>(),
            );
        }
        Kind::Bool => {
            doc.add_bool(tantivy_field, reader.as_bool());
        }
        Kind::F32 | Kind::F64 => {
            doc.add_f64(tantivy_field, reader.as_f64());
        }
        Kind::U8 | Kind::U16 | Kind::U32 | Kind::U64 => {
            doc.add_u64(tantivy_field, reader.as_u64());
        }
        Kind::I8 | Kind::I16 | Kind::I32 | Kind::I64 => {
            doc.add_i64(tantivy_field, reader.as_i64());
        }
        Kind::String | Kind::Markdown | Kind::Json | Kind::Url => {
            doc.add_text(tantivy_field, reader.as_str());
        }
        Kind::Timestamp { unit } => match unit {
            TimeUnit::Seconds => {
                doc.add_i64(tantivy_field, reader.as_i64());
            }
        },
        _ => {
            tracing::error!("kind '{:?}' is not currently searchable", field.kind);
        }
    }
}

fn add_field_to_doc_json(
    doc: &mut TantivyDocument,
    kind: &Kind,
    tantivy_field: tantivy::schema::Field,
    value: &Value,
) {
    match kind {
        Kind::Uuid => {
            let bytes = match value {
                Value::Array(v) => {
                    let mut uuid_bytes = [0u8; 16];

                    for (i, value) in v.iter().enumerate() {
                        if i < 16 {
                            if let Some(val) = value.as_u64() {
                                let byte = val as u8;
                                uuid_bytes[i] = byte;
                            }
                        }
                    }
                    uuid_bytes
                }
                Value::String(v) => match uuid::Uuid::from_str(v.as_str()) {
                    Ok(uuid) => *uuid.as_bytes(),
                    Err(err) => {
                        tracing::error!("{err}");
                        [0u8; 16]
                    }
                },
                _ => [0u8; 16],
            };

            doc.add_bytes(tantivy_field, &bytes[..]);
        }
        Kind::Bool => {
            doc.add_bool(tantivy_field, value.as_bool().unwrap_or(false));
        }
        Kind::F32 | Kind::F64 => {
            doc.add_f64(tantivy_field, value.as_f64().unwrap_or(0.0));
        }
        Kind::U8 | Kind::U16 | Kind::U32 | Kind::U64 => {
            doc.add_u64(tantivy_field, value.as_u64().unwrap_or(0));
        }
        Kind::I8 | Kind::I16 | Kind::I32 | Kind::I64 => {
            doc.add_i64(tantivy_field, value.as_i64().unwrap_or(0));
        }
        Kind::String | Kind::Markdown | Kind::Json | Kind::Url => {
            doc.add_text(tantivy_field, value.as_str().unwrap_or(""));
        }
        Kind::Timestamp { unit } => match unit {
            TimeUnit::Seconds => {
                doc.add_i64(tantivy_field, value.as_i64().unwrap_or(0));
            }
        },
        _ => {
            tracing::error!("kind '{:?}' is not currently searchable", kind);
        }
    }
}

fn get_term(
    kind: &Kind,
    field: tantivy::schema::Field,
    value: &[u8],
) -> Result<Term, Box<dyn Error>> {
    match kind {
        Kind::Uuid => Ok(Term::from_field_bytes(field, &value)),
        Kind::Bool => Ok(Term::from_field_bool(
            field,
            if value.len() == 1 {
                value[0] == 1
            } else {
                false
            },
        )),
        Kind::F32 => Ok(Term::from_field_f64(
            field,
            f32::from_be_bytes(value[..].try_into()?).into(),
        )),
        Kind::F64 => Ok(Term::from_field_f64(
            field,
            f64::from_be_bytes(value[..].try_into()?),
        )),
        Kind::U8 => Ok(Term::from_field_u64(
            field,
            u8::from_be_bytes(value[..].try_into()?).into(),
        )),
        Kind::U16 => Ok(Term::from_field_u64(
            field,
            u16::from_be_bytes(value[..].try_into()?).into(),
        )),
        Kind::U32 => Ok(Term::from_field_u64(
            field,
            u32::from_be_bytes(value[..].try_into()?).into(),
        )),
        Kind::U64 => Ok(Term::from_field_u64(
            field,
            u64::from_be_bytes(value[..].try_into()?),
        )),
        Kind::I8 => Ok(Term::from_field_i64(
            field,
            i8::from_be_bytes(value[..].try_into()?).into(),
        )),
        Kind::I16 => Ok(Term::from_field_i64(
            field,
            i16::from_be_bytes(value[..].try_into()?).into(),
        )),
        Kind::I32 => Ok(Term::from_field_i64(
            field,
            i32::from_be_bytes(value[..].try_into()?).into(),
        )),
        Kind::I64 => Ok(Term::from_field_i64(
            field,
            i64::from_be_bytes(value[..].try_into()?),
        )),
        Kind::String | Kind::Markdown | Kind::Url => {
            Ok(Term::from_field_text(field, std::str::from_utf8(value)?))
        }
        Kind::Json => Ok(Term::from_field_json_path(
            field,
            std::str::from_utf8(value)?,
            true,
        )),
        Kind::Timestamp { unit } => match unit {
            TimeUnit::Seconds => Ok(Term::from_field_i64(
                field,
                i64::from_be_bytes(value[..].try_into()?),
            )),
        },
        _ => Err(format!("cannot search kind {:?}", kind).into()),
    }
}

fn field_to_bytes(field: &Field, reader: &Reader<&[u8]>) -> Bytes {
    let mut out = BytesMut::new();

    match &field.kind {
        Kind::Uuid => {
            for byte in reader.as_vector().iter() {
                out.put_u8(byte.as_u8());
            }
        }
        Kind::Bool => {
            if reader.as_bool() {
                out.put_u8(1);
            } else {
                out.put_u8(0);
            }
        }
        Kind::F32 => out.put_f32(reader.as_f32()),
        Kind::F64 => out.put_f64(reader.as_f64()),
        Kind::U8 => out.put_u8(reader.as_u8()),
        Kind::U16 => out.put_u16(reader.as_u16()),
        Kind::U32 => out.put_u32(reader.as_u32()),
        Kind::U64 => out.put_u64(reader.as_u64()),
        Kind::I8 => out.put_i8(reader.as_i8()),
        Kind::I16 => out.put_i16(reader.as_i16()),
        Kind::I32 => out.put_i32(reader.as_i32()),
        Kind::I64 => out.put_i64(reader.as_i64()),
        Kind::String | Kind::Markdown | Kind::Json | Kind::Url => {
            out.put(reader.as_str().as_bytes());
        }
        Kind::Timestamp { unit } => match unit {
            TimeUnit::Seconds => out.put_i64(reader.as_i64()),
        },
        _ => {
            tracing::error!(
                "kind '{:?}' does not support encrypted/compressed",
                field.kind
            );
        }
    }

    out.into()
}

fn push_field_from_bytes(
    field: &Field,
    bytes: &Vec<u8>,
    dest: &mut flexbuffers::VectorBuilder,
) -> Result<(), Box<dyn Error>> {
    match &field.kind {
        Kind::Uuid => dest.push(bytes),
        Kind::Bool => dest.push(if bytes.len() == 1 {
            bytes[0] == 1
        } else {
            false
        }),
        Kind::F32 => dest.push(f32::from_be_bytes(bytes[..].try_into()?)),
        Kind::F64 => dest.push(f64::from_be_bytes(bytes[..].try_into()?)),
        Kind::U8 => dest.push(u8::from_be_bytes(bytes[..].try_into()?)),
        Kind::U16 => dest.push(u16::from_be_bytes(bytes[..].try_into()?)),
        Kind::U32 => dest.push(u32::from_be_bytes(bytes[..].try_into()?)),
        Kind::U64 => dest.push(u64::from_be_bytes(bytes[..].try_into()?)),
        Kind::I8 => dest.push(i8::from_be_bytes(bytes[..].try_into()?)),
        Kind::I16 => dest.push(i16::from_be_bytes(bytes[..].try_into()?)),
        Kind::I32 => dest.push(i32::from_be_bytes(bytes[..].try_into()?)),
        Kind::I64 => dest.push(i64::from_be_bytes(bytes[..].try_into()?)),
        Kind::String | Kind::Markdown | Kind::Json | Kind::Url => {
            dest.push(std::str::from_utf8(bytes)?)
        }
        Kind::Timestamp { unit } => match unit {
            TimeUnit::Seconds => dest.push(i64::from_be_bytes(bytes[..].try_into()?)),
        },
        _ => {
            tracing::error!(
                "kind '{:?}' does not support encrypted/compressed",
                field.kind
            );
        }
    }

    Ok(())
}

enum Transaction<'a> {
    Read(&'a ReadTransaction<'a>),
    Write(&'a WriteTransaction<'a>),
}

enum Accessor<'a> {
    Const(&'a ConstAccessor<'a>),
    Write(&'a WriteAccessor<'a>),
}

#[derive(Debug)]
pub enum ArtifactKind {
    Template,
    Action,
}

#[derive(Debug)]
pub enum CacheKind {
    Template,
    Action,
    Integration,
}

/// For non-many relationships, limit can be 1 or 0 and cursor is never evaluated.
/// ((field idx, limit, cursor), next depth)
#[derive(Clone, Debug)]
pub struct RefDepth(pub Vec<((u8, u8, Option<[u8; 16]>), RefDepth)>);

/// used for queryable fields.
#[derive(Clone, Debug)]
pub enum QueryExpression {
    Gte,
    Gt,
    Lte,
    Lt,
    Eq,
    BeginsWith,
}

impl QueryExpression {
    pub fn as_byte(&self) -> u8 {
        match self {
            Self::Gte => 0,
            Self::Lte => 1,
            Self::Eq => 2,
            Self::Gt => 3,
            Self::Lt => 4,
            Self::BeginsWith => 5,
        }
    }
}

pub struct Storage {
    /// DB env
    env: Arc<Environment>,

    /// Vec of auto incrementing ints per-model
    auto_ints: Vec<Arc<Mutex<usize>>>,

    /// key([model_byte][int_id]) -> value(flexbuffer encoded)
    item_db: Arc<Database<'static>>,
    /// key([model_idx][field_idx][indexed_value]) -> value([kind][int_id])
    index_db: Arc<Database<'static>>,
    /// key([model_idx][field_idx][indexed_value]) -> value(Vec<[kind][int_id]>)
    query_db: Arc<Database<'static>>,

    /// stores static assets to be served by web server
    asset_db: Arc<Database<'static>>,
    /// stores artifacts to be executed by plugin and template tasks
    artifact_db: Arc<Database<'static>>,
    /// stores cached results
    cache_db: Arc<Database<'static>>,
    /// stores the content to be piped into template renderers
    ///
    /// key([definition_idx][field_idx][indexed_value]) -> value([flexbuffer_bytes])
    ///
    /// in the 'flexbuffer_bytes' references are stored as a vector of the internal item_keys.
    content_db: Arc<Database<'static>>,
    /// stores application secrets.
    secrets_db: Arc<Database<'static>>,

    /// used for server-side field encryption
    encryption_key: [u8; 32],

    model_configs: Vec<ModelConfig>,
    model_config_map: HashMap<String, ModelConfig>,
    content_defs: Vec<ContentDefinition>,
    content_def_map: HashMap<String, ContentDefinition>,

    /// only for refs that are many. only a single many reference
    /// to another model can exist on a given model.
    ///
    /// (model, field) -> (model idx, field idx, fields, is_many)
    cross_refs: HashMap<(u8, u8), (u8, u8, Vec<Field>, bool)>,

    model_search_indexes: Vec<Option<(Schema, Index, tantivy::IndexReader)>>,
    content_search_indexes: Vec<Option<(Schema, Index, tantivy::IndexReader)>>,

    /// whether or not to log storage sizes
    log_size: bool,
}

/// storage mechanism for ordinary applications.
impl Storage {
    pub fn new(
        mut model_configs: Vec<ModelConfig>,
        mut content_defs: Vec<ContentDefinition>,
        encryption_key: [u8; 32],
        env: Arc<Environment>,
        search_dir: impl AsRef<Path>,
        log_size: bool,
    ) -> Result<Self, Box<dyn Error>> {
        let item_db = Arc::new(Database::open(
            env.clone(),
            Some("item"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);
        let index_db = Arc::new(Database::open(
            env.clone(),
            Some("index"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);
        let query_db = Arc::new(Database::open(
            env.clone(),
            Some("query"),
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
        let cache_db = Arc::new(Database::open(
            env.clone(),
            Some("cache"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);
        let content_db = Arc::new(Database::open(
            env.clone(),
            Some("content"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);
        let secrets_db = Arc::new(Database::open(
            env.clone(),
            Some("secrets"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        let mut auto_ints = vec![];
        let mut cross_refs = HashMap::new();

        model_configs.sort_by(|a, b| a.idx.cmp(&b.idx));
        for config in &mut model_configs {
            config.fields.sort_by(|a, b| a.idx.cmp(&b.idx));
        }

        let mut model_config_map = HashMap::new();
        let mut model_search_indexes = vec![];

        for config in &model_configs {
            model_config_map.insert(config.name.clone(), config.clone());

            let mut schema_builder = Schema::builder();

            let should_build = build_schema_for_fields(&mut schema_builder, &config.fields, true);

            if should_build {
                let schema = schema_builder.build();

                let index_dir = search_dir
                    .as_ref()
                    .join("model")
                    .join(config.idx.to_string());
                std::fs::create_dir_all(&index_dir)?;

                let dir = MmapDirectory::open(index_dir)?;
                let index = Index::open_or_create(dir, schema.clone())?;

                let reader = index
                    .reader_builder()
                    .reload_policy(tantivy::ReloadPolicy::OnCommitWithDelay);

                model_search_indexes.push(Some((schema, index, reader.try_into()?)));
            } else {
                model_search_indexes.push(None);
                drop(schema_builder);
            }

            let txn = ReadTransaction::new(env.clone())?;
            let access = txn.access();

            let mut item_cursor = txn.cursor(item_db.clone())?;

            match item_cursor.seek_range_k::<[u8], [u8]>(&access, &[config.idx]) {
                Ok((key, _)) => {
                    let model_idx = key[0];

                    if model_idx == config.idx {
                        let mut curr = &key[1..];

                        loop {
                            match item_cursor.next::<[u8], [u8]>(&access) {
                                Ok((key, _)) => {
                                    if key[0] != config.idx {
                                        match curr.len() {
                                            1 => auto_ints
                                                .push(Arc::new(Mutex::new(curr[0] as usize))),
                                            2 => auto_ints.push(Arc::new(Mutex::new(
                                                u16::from_be_bytes(curr.try_into()?) as usize,
                                            ))),
                                            4 => auto_ints.push(Arc::new(Mutex::new(
                                                u32::from_be_bytes(curr.try_into()?) as usize,
                                            ))),
                                            _ => auto_ints.push(Arc::new(Mutex::new(
                                                u64::from_be_bytes(curr.try_into()?) as usize,
                                            ))),
                                        }
                                        break;
                                    } else {
                                        curr = &key[1..];
                                    }
                                }
                                Err(_) => {
                                    match curr.len() {
                                        1 => auto_ints.push(Arc::new(Mutex::new(curr[0] as usize))),
                                        2 => auto_ints.push(Arc::new(Mutex::new(
                                            u16::from_be_bytes(curr.try_into()?) as usize,
                                        ))),
                                        4 => auto_ints.push(Arc::new(Mutex::new(
                                            u32::from_be_bytes(curr.try_into()?) as usize,
                                        ))),
                                        _ => auto_ints.push(Arc::new(Mutex::new(
                                            u64::from_be_bytes(curr.try_into()?) as usize,
                                        ))),
                                    }
                                    break;
                                }
                            }
                        }
                    } else {
                        auto_ints.push(Arc::new(Mutex::new(0)));
                    }
                }
                Err(_) => {
                    auto_ints.push(Arc::new(Mutex::new(0)));
                }
            };

            for field in &config.fields {
                match &field.kind {
                    Kind::Ref {
                        model,
                        field: _ref_field,
                        many: _many,
                    } => {
                        for ref_config in &model_configs {
                            if ref_config.name == *model {
                                for ref_field in &ref_config.fields {
                                    match &ref_field.kind {
                                        Kind::Ref {
                                            model: back_ref_model,
                                            many: back_ref_many,
                                            field: _back_ref_field,
                                        } => {
                                            if *back_ref_model == config.name {
                                                cross_refs.insert(
                                                    (config.idx, field.idx),
                                                    (
                                                        ref_config.idx,
                                                        ref_field.idx,
                                                        ref_config.fields.clone(),
                                                        back_ref_many == &Some(true),
                                                    ),
                                                );
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        content_defs.sort_by(|a, b| a.idx.cmp(&b.idx));
        for def in &mut content_defs {
            def.fields.sort_by(|a, b| a.idx.cmp(&b.idx));
        }

        let mut content_def_map = HashMap::new();
        let mut content_search_indexes = vec![];

        for def in &content_defs {
            content_def_map.insert(def.name.clone(), def.clone());

            let mut schema_builder = Schema::builder();

            let should_build = build_schema_for_fields(&mut schema_builder, &def.fields, false);

            if should_build {
                let schema = schema_builder.build();

                let index_dir = search_dir
                    .as_ref()
                    .join("content")
                    .join(def.idx.to_string());
                std::fs::create_dir_all(&index_dir)?;

                let dir = MmapDirectory::open(index_dir)?;
                let index = Index::open_or_create(dir, schema.clone())?;

                let reader = index
                    .reader_builder()
                    .reload_policy(tantivy::ReloadPolicy::OnCommitWithDelay);

                content_search_indexes.push(Some((schema, index, reader.try_into()?)));
            } else {
                content_search_indexes.push(None);
                drop(schema_builder);
            }
        }

        Ok(Self {
            env: env.clone(),

            auto_ints,
            encryption_key,

            item_db,
            index_db,
            query_db,

            asset_db,
            artifact_db,
            cache_db,
            content_db,
            secrets_db,

            model_configs,
            model_config_map,
            content_defs,
            content_def_map,

            cross_refs,

            model_search_indexes,
            content_search_indexes,

            log_size,
        })
    }

    pub fn stat(&self) -> Result<Stat, Box<dyn Error>> {
        let stat = self.env.stat()?;
        return Ok(stat);
    }

    #[instrument(skip(self, objects), err)]
    pub fn update_content(&self, objects: Vec<ContentObject>) -> Result<(), Box<dyn Error>> {
        let mut size = 0;
        let mut inserts = 0;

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

            let mut seen_instances = HashSet::new();

            for object in objects {
                let mut keys = HashSet::new();
                let mut real_fields_map = HashMap::new();

                for field in &object.fields {
                    real_fields_map.insert(field.name.clone(), &field.value);
                }

                let mut field_name_map = HashMap::new();

                let mut search = None;

                if let Some(content_def) = self.content_def_map.get(&object.instance_of) {
                    if let Some(searchable) =
                        self.content_search_indexes.get(content_def.idx as usize)
                    {
                        if let Some((schema, index, _reader)) = searchable {
                            let writer: IndexWriter = index.writer(15_000_000)?;

                            if !seen_instances.contains(&object.instance_of) {
                                writer.delete_all_documents()?;
                                seen_instances.insert(object.instance_of.clone());
                            }

                            search = Some((TantivyDocument::default(), schema, index, writer))
                        }
                    }

                    let mut first_indexed = true;

                    for field in &content_def.fields {
                        field_name_map.insert(
                            &field.name,
                            (field.idx, field.kind.clone(), field.searchable),
                        );

                        if field.indexed == Some(true) {
                            if let Some(real_field_value) = real_fields_map.get(&field.name) {
                                match field.kind {
                                    Kind::String | Kind::Url => {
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

                                            if first_indexed {
                                                if let Some((doc, schema, _index, _writer)) =
                                                    &mut search
                                                {
                                                    let tantivy_field =
                                                        schema.get_field(&field.idx.to_string())?;
                                                    doc.add_bytes(tantivy_field, &key);
                                                }

                                                first_indexed = false;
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

                                            if first_indexed {
                                                if let Some((doc, schema, _index, _writer)) =
                                                    &mut search
                                                {
                                                    let tantivy_field =
                                                        schema.get_field(&field.idx.to_string())?;
                                                    doc.add_bytes(tantivy_field, &key);
                                                }

                                                first_indexed = false;
                                            }

                                            keys.insert(key);
                                        }
                                    }
                                    _ => {
                                        return Err(
                                            "cannot index on type non-uuid/string/url types".into(),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }

                let mut sorted_fields = object.fields.clone();

                sorted_fields.sort_by(|a, b| {
                    if let Some((idx1, _, _)) = field_name_map.get(&a.name) {
                        if let Some((idx2, _, _)) = field_name_map.get(&b.name) {
                            idx1.cmp(&idx2)
                        } else {
                            0.cmp(&0)
                        }
                    } else {
                        0.cmp(&0)
                    }
                });

                let mut object_builder =
                    flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
                let mut object_vector = object_builder.start_vector();

                for field in sorted_fields {
                    if let Some((field_idx, kind, searchable)) = field_name_map.get(&field.name) {
                        json_to_flexbuffer_vec(kind, &field.value, &mut object_vector)?;

                        if searchable == &Some(true) {
                            if let Some((doc, schema, _index, _writer)) = &mut search {
                                let tantivy_field = schema.get_field(&field_idx.to_string())?;
                                add_field_to_doc_json(doc, kind, tantivy_field, &field.value);
                            }
                        }
                    }
                }

                object_vector.end_vector();

                for key in keys {
                    let object = object_builder.view();

                    access.put(&self.content_db, &key, object, put::Flags::empty())?;

                    inserts += 1;

                    if self.log_size {
                        size += object.len() + key.len();
                    }
                }

                if let Some((doc, _schema, _index, mut writer)) = search {
                    writer.add_document(doc)?;
                    writer.commit()?;
                }
            }
        }

        if self.log_size {
            tracing::info!(inserts, size = %bytesize::ByteSize(size as u64));
        } else {
            tracing::info!(inserts);
        }

        txn.commit()?;

        Ok(())
    }

    #[instrument(skip(self, def_idx, field_idx, field_value), fields(i, nm), err)]
    pub fn get_content(
        &self,
        def_idx: u8,
        field_idx: u8,
        field_value: &[u8],
    ) -> Result<Bytes, Box<dyn Error>> {
        if let Some(content_def) = self.content_defs.get(def_idx as usize) {
            let curr_span = tracing::Span::current();
            curr_span.record("i", content_def.idx);
            curr_span.record("nm", &content_def.name);

            if let Some(field) = content_def.fields.get(field_idx as usize) {
                match field.kind {
                    Kind::String | Kind::Url => tracing::info!(
                        f = field.idx,
                        nm = field.name,
                        v = std::str::from_utf8(field_value)?
                    ),
                    Kind::Uuid => {
                        if field_value.len() == 16 {
                            let uuid: [u8; 16] = field_value[0..16].try_into()?;
                            tracing::info!(
                                f = field.idx,
                                nm = field.name,
                                v = Uuid::from_bytes(uuid).to_string()
                            )
                        } else {
                            return Err("uuid is not 16 bytes".into());
                        }
                    }
                    _ => tracing::error!("kind {:?} not yet supported as indexable", field.kind),
                }

                let mut key = vec![def_idx, field_idx];
                key.extend_from_slice(field_value);

                let txn = ReadTransaction::new(self.env.clone())?;

                let access = txn.access();
                let result = access.get(&self.content_db, &key)?;

                return Ok(Bytes::copy_from_slice(result));
            } else {
                return Err(format!(
                    "no field idx {} for content definition {}",
                    field_idx, def_idx
                )
                .into());
            }
        } else {
            return Err(format!("no content definition for idx {}", def_idx).into());
        }
    }

    #[instrument(skip(self, def_idx), fields(i, nm), err)]
    pub fn list_content(&self, def_idx: u8) -> Result<Bytes, Box<dyn Error>> {
        if let Some(content_def) = self.content_defs.get(def_idx as usize) {
            let curr_span = tracing::Span::current();
            curr_span.record("i", content_def.idx);
            curr_span.record("nm", &content_def.name);

            let mut count = 0;

            let mut objects_builder =
                flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
            let mut objects_vec = objects_builder.start_vector();

            let txn = ReadTransaction::new(self.env.clone())?;
            let access = txn.access();

            let mut object_cursor = txn.cursor(self.content_db.clone())?;

            let (k, v) = object_cursor.seek_range_k::<[u8], [u8]>(&access, &[def_idx])?;

            count += 1;
            objects_vec.push(v);

            let initial_field = k[1];

            loop {
                if let Ok((k, v)) = object_cursor.next::<[u8], [u8]>(&access) {
                    if k[1] != initial_field {
                        break;
                    }

                    if k[0] == def_idx {
                        count += 1;
                        objects_vec.push(v);
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }

            objects_vec.end_vector();
            tracing::info!(ct = count);

            return Ok(Bytes::copy_from_slice(objects_builder.view()));
        }

        Err(format!("no content definition for idx {}", def_idx).into())
    }

    #[instrument(skip(self, value, def_idx, field_idx), fields(i, nm), err)]
    pub fn search_content(
        &self,
        def_idx: u8,
        field_idx: u8,
        value: &[u8],
    ) -> Result<Bytes, Box<dyn Error>> {
        if let Some(content_def) = self.content_defs.get(def_idx as usize) {
            let curr_span = tracing::Span::current();
            curr_span.record("i", &content_def.idx);
            curr_span.record("nm", &content_def.name);

            if let Some(first_indexed_field) =
                content_def.fields.iter().find(|v| v.indexed == Some(true))
            {
                if let Some(searchable) = self.content_search_indexes.get(def_idx as usize) {
                    if let Some((schema, _index, reader)) = searchable {
                        if let Some(content_field) = content_def.fields.get(field_idx as usize) {
                            let field = schema.get_field(&field_idx.to_string())?;

                            let term = get_term(&content_field.kind, field, value)?;
                            let query = FuzzyTermQuery::new(term, 2, true);

                            let searcher = reader.searcher();
                            let docs = searcher.search(&query, &TopDocs::with_limit(255))?;

                            let mut objects_builder =
                                flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
                            let mut objects_vec = objects_builder.start_vector();

                            let txn = ReadTransaction::new(self.env.clone())?;
                            let access = txn.access();

                            tracing::info!(count = docs.len());

                            for (_score, doc_addr) in docs {
                                let doc: TantivyDocument = searcher.doc(doc_addr)?;
                                if let Some(indexed_val) = doc.get_first(
                                    schema.get_field(&first_indexed_field.idx.to_string())?,
                                ) {
                                    if let Some(indexed_val) = indexed_val.as_bytes() {
                                        let v = access
                                            .get::<[u8], [u8]>(&self.content_db, indexed_val)?;

                                        objects_vec.push(v);
                                    }
                                }
                            }

                            objects_vec.end_vector();

                            return Ok(Bytes::copy_from_slice(objects_builder.view()));
                        } else {
                            return Err(format!(
                                "no field idx {} for content {}",
                                field_idx, def_idx
                            )
                            .into());
                        }
                    } else {
                        return Err(format!("content {} has no searchable fields", def_idx).into());
                    }
                } else {
                    return Err(format!("content {} has no searchable fields", def_idx).into());
                }
            } else {
                return Err(format!("content {} has no indexed fields", def_idx).into());
            }
        } else {
            return Err(format!("no content definition at idx {}", def_idx).into());
        }
    }

    #[instrument(skip(self, content, idx, kind), err)]
    pub fn put_artifact(
        &self,
        idx: u8,
        kind: ArtifactKind,
        content: &[u8],
    ) -> Result<(), Box<dyn Error>> {
        let txn = WriteTransaction::new(self.env.clone())?;

        let key = match kind {
            ArtifactKind::Action => [0, idx],
            ArtifactKind::Template => [1, idx],
        };

        {
            let mut access = txn.access();
            access.put(&self.artifact_db, &key, &content[..], put::Flags::empty())?;
        }

        txn.commit()?;

        if self.log_size {
            tracing::info!(
                size = %bytesize::ByteSize((key.len() + content.len()) as u64)
            );
        }

        Ok(())
    }

    #[instrument(skip(self), err(level = Level::WARN))]
    pub fn get_artifact(&self, idx: u8, kind: ArtifactKind) -> Result<Bytes, Box<dyn Error>> {
        let key = match kind {
            ArtifactKind::Action => [0, idx],
            ArtifactKind::Template => [1, idx],
        };

        let txn = ReadTransaction::new(self.env.clone())?;

        let access = txn.access();
        let result = access.get(&self.artifact_db, &key)?;

        Ok(Bytes::copy_from_slice(result))
    }

    #[instrument(skip(self), err)]
    pub fn del_artifact(&self, idx: u8, kind: ArtifactKind) -> Result<(), Box<dyn Error>> {
        let key = match kind {
            ArtifactKind::Action => [0, idx],
            ArtifactKind::Template => [1, idx],
        };

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();
            access.del_key(&self.artifact_db, &key)?;
        }

        txn.commit()?;

        Ok(())
    }

    pub fn write_txn(&self) -> Result<WriteTransaction<'_>, Box<dyn Error>> {
        let txn = WriteTransaction::new(self.env.clone())?;
        Ok(txn)
    }

    #[instrument(skip(self, asset, path), err)]
    pub fn put_asset(&self, path: &str, asset: Bytes) -> Result<(), Box<dyn Error>> {
        let path_bytes = path.as_bytes();

        if self.log_size {
            tracing::info!(
                path,
                size = %bytesize::ByteSize((path_bytes.len() + asset.len()) as u64)
            );
        } else {
            tracing::info!(path);
        }

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();
            access.put(&self.asset_db, path_bytes, &asset[..], put::Flags::empty())?;
        }

        txn.commit()?;

        Ok(())
    }

    #[instrument(skip(self, path), err(level = Level::WARN))]
    pub fn get_asset(&self, path: &str) -> Result<Bytes, Box<dyn Error>> {
        tracing::info!(path);

        let txn = ReadTransaction::new(self.env.clone())?;

        let access = txn.access();
        let result = access.get(&self.asset_db, path.as_bytes())?;

        Ok(Bytes::copy_from_slice(result))
    }

    #[instrument(skip(self, path), err)]
    pub fn del_asset(&self, path: &str) -> Result<(), Box<dyn Error>> {
        tracing::info!(path);

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();
            access.del_key(&self.asset_db, path.as_bytes())?;
        }

        txn.commit()?;

        Ok(())
    }

    /// Check the `cache_db` for a hit; returns Err() if not.
    #[instrument(skip(self, kind, idx, addr), err(level = Level::WARN))]
    pub fn check(&self, kind: CacheKind, idx: u8, addr: &[u8]) -> Result<Bytes, Box<dyn Error>> {
        let mut key = BytesMut::new();

        match kind {
            CacheKind::Action => key.put_u8(0),
            CacheKind::Template => key.put_u8(1),
            CacheKind::Integration => key.put_u8(2),
        };

        key.put_u8(idx);
        key.put(addr);

        let txn = ReadTransaction::new(self.env.clone())?;
        let access = txn.access();

        let result = access.get(&self.cache_db, &key[..])?;

        Ok(Bytes::copy_from_slice(result))
    }

    /// Caches item for kind and index at specified addr.
    #[instrument(skip(self, kind, idx, addr, val), err)]
    pub fn cache(
        &self,
        kind: CacheKind,
        idx: u8,
        addr: &[u8],
        val: Bytes,
    ) -> Result<(), Box<dyn Error>> {
        let mut key = BytesMut::new();

        match kind {
            CacheKind::Action => key.put_u8(0),
            CacheKind::Template => key.put_u8(1),
            CacheKind::Integration => key.put_u8(2),
        };

        key.put_u8(idx);
        key.put(addr);

        if self.log_size {
            tracing::info!(
                size = %bytesize::ByteSize((addr.len() + key.len()) as u64)
            );
        }

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();
            access.put(&self.cache_db, &key[..], &val[..], put::Flags::empty())?;
        }

        txn.commit()?;

        Ok(())
    }

    /// Stores a secret for the application.
    #[instrument(skip(self, name, value), err)]
    pub fn store_secret(&self, name: &str, value: &str) -> Result<(), Box<dyn Error>> {
        tracing::info!(name);

        let cipher = XChaCha20Poly1305::new(&self.encryption_key.into());
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();

            match cipher.encrypt(&nonce, value.as_bytes()) {
                Ok(mut encrypted) => {
                    encrypted.extend_from_slice(&nonce);
                    access.put(
                        &self.secrets_db,
                        name.as_bytes(),
                        &encrypted,
                        put::Flags::empty(),
                    )?;
                }
                Err(err) => {
                    return Err(err.to_string().into());
                }
            }
        }

        txn.commit()?;

        Ok(())
    }

    /// Retrieves a secret for the application.
    #[instrument(skip(self, name), err)]
    pub fn retrieve_secret(&self, name: &str) -> Result<String, Box<dyn Error>> {
        tracing::info!(name);

        let cipher = XChaCha20Poly1305::new(&self.encryption_key.into());

        let txn = ReadTransaction::new(self.env.clone())?;
        let access = txn.access();

        let result = access.get::<[u8], [u8]>(&self.secrets_db, name.as_bytes())?;

        let ciphertext_len = result.len() - 24;

        match cipher.decrypt(
            XNonce::from_slice(&result[ciphertext_len..]),
            &result[..ciphertext_len],
        ) {
            Ok(plaintext) => Ok(String::from(std::str::from_utf8(&plaintext)?)),
            Err(err) => {
                return Err(err.to_string().into());
            }
        }
    }

    fn encrypt_compress_copy_to(
        &self,
        field: &Field,
        reader: &flexbuffers::Reader<&[u8]>,
        item: &mut flexbuffers::VectorBuilder,
    ) -> Result<(), Box<dyn Error>> {
        if field.encrypted == Some(true) {
            if field.indexed == Some(true)
                || field.queryable == Some(true)
                || field.searchable == Some(true)
            {
                return Err("cannot encrypt indexed/queryable/searchable fields".into());
            }

            let cipher = XChaCha20Poly1305::new(&self.encryption_key.into());
            let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);

            let plaintext = if field.compressed == Some(true) {
                let bytes = field_to_bytes(&field, &reader);
                Bytes::copy_from_slice(
                    &zstd::stream::encode_all(std::io::Cursor::new(bytes), 4)?[..],
                )
            } else {
                field_to_bytes(&field, &reader)
            };

            match cipher.encrypt(&nonce, &plaintext[..]) {
                Ok(mut v) => {
                    v.extend_from_slice(&nonce);
                    item.push(&v);
                }
                Err(err) => {
                    tracing::error!(%err);
                }
            };
        } else {
            if field.compressed == Some(true) {
                let bytes = field_to_bytes(&field, &reader);
                let compressed = zstd::stream::encode_all(std::io::Cursor::new(bytes), 4)?;

                item.push(&compressed);
            } else {
                field.kind.copy_to(&reader, item)?;
            }
        }

        Ok(())
    }

    #[instrument(skip(self, payload, model_idx, txn), fields(i, nm, uuid), err)]
    pub fn insert_model<'a>(
        &self,
        model_idx: u8,
        payload: &[u8],
        txn: Option<WriteTransaction<'_>>,
    ) -> Result<[u8; 16], Box<dyn Error>> {
        if let Some(model) = self.model_configs.get(model_idx as usize) {
            let curr_span = tracing::Span::current();
            curr_span.record("i", &model.idx);
            curr_span.record("nm", &model.name);

            let mut size: isize = 0;
            let mut inserts = 0;

            let root_vec = flexbuffers::Reader::get_root(payload)?.as_vector();

            let mut builder = flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
            let mut item = builder.start_vector();

            let uuid = match &model.uuid {
                Some(uuid_version) => match uuid_version {
                    UuidVersion::V4 => {
                        let uuid = Uuid::new_v4();
                        curr_span.record("uuid", uuid.to_string());

                        *uuid.as_bytes()
                    }
                    UuidVersion::V7 => {
                        let uuid = Uuid::now_v7();
                        curr_span.record("uuid", uuid.to_string());

                        *uuid.as_bytes()
                    }
                },
                None => {
                    let uuid = Uuid::new_v4();
                    curr_span.record("uuid", uuid.to_string());

                    *uuid.as_bytes()
                }
            };

            let mut model_prefixed_uuid = BytesMut::new();

            model_prefixed_uuid.put_u8(model_idx);
            // 0 field
            model_prefixed_uuid.put_u8(0);
            model_prefixed_uuid.put(&uuid[..]);

            let curr = if let Some(auto_int) = self.auto_ints.get(model_idx as usize) {
                let mut auto_int = auto_int.lock();
                *auto_int += 1;

                *auto_int
            } else {
                return Err("no auto int".into());
            };

            let mut item_key = BytesMut::new();

            item_key.put_u8(model_idx);

            match curr {
                0..=255 => {
                    item_key.put_u8(curr as u8);
                }
                256..=65_535 => {
                    item_key.put(&(curr as u16).to_be_bytes()[..]);
                }
                65_536..=4_294_967_295 => {
                    item_key.put(&(curr as u32).to_be_bytes()[..]);
                }
                _ => {
                    item_key.put(&(curr as u64).to_be_bytes()[..]);
                }
            };

            item.push(&uuid[..]);

            let mut search = None;

            if let Some(searchable) = self.model_search_indexes.get(model_idx as usize) {
                if let Some((schema, index, _reader)) = searchable {
                    let mut doc = TantivyDocument::default();
                    let id_field = schema.get_field("0")?;
                    doc.add_bytes(id_field, &item_key[..]);

                    search = Some((doc, schema, index))
                }
            }

            let txn = match txn {
                Some(txn) => txn,
                None => WriteTransaction::new(self.env.clone())?,
            };

            {
                let mut access = txn.access();

                access.put(
                    &self.index_db,
                    &model_prefixed_uuid[..],
                    &item_key[..],
                    put::Flags::empty(),
                )?;
                inserts += 1;
                size += model_prefixed_uuid.len() as isize + item_key.len() as isize;

                for field in &model.fields {
                    let reader = root_vec.idx(field.idx as usize - 1);

                    if let Kind::Ref {
                        model: _,
                        field: _,
                        many,
                    } = &field.kind
                    {
                        if let Some((ref_model_idx, ref_field_idx, ref_model_fields, ref_is_many)) =
                            self.cross_refs.get(&(model_idx, field.idx))
                        {
                            // many-to-many
                            if many == &Some(true) && *ref_is_many {
                                let mut refs = item.start_vector();
                                let mut seen_uuids = HashSet::new();

                                for uuid in reader.as_vector().iter() {
                                    let mut lookup = BytesMut::new();

                                    lookup.put_u8(*ref_model_idx);
                                    lookup.put_u8(0);

                                    for uuid_byte in uuid.as_vector().iter() {
                                        lookup.put_u8(uuid_byte.as_u8());
                                    }

                                    if seen_uuids.contains(&lookup[2..18]) {
                                        continue;
                                    } else {
                                        seen_uuids.insert(Bytes::copy_from_slice(&lookup[2..18]));
                                    }

                                    let ref_item_id =
                                        access.get::<[u8], [u8]>(&self.index_db, &lookup[..])?;
                                    let ref_item_id = Bytes::copy_from_slice(ref_item_id);

                                    refs.push(&ref_item_id[..]);

                                    // update foreign
                                    let ref_item = access
                                        .get::<[u8], [u8]>(&self.item_db, &ref_item_id[..])?;

                                    let root_vec =
                                        flexbuffers::Reader::get_root(ref_item)?.as_vector();
                                    let mut builder = flexbuffers::Builder::new(
                                        flexbuffers::BuilderOptions::SHARE_NONE,
                                    );
                                    let mut builder_vec = builder.start_vector();

                                    builder_vec.push(&lookup[2..18]);

                                    for ref_field in ref_model_fields {
                                        if &ref_field.idx == ref_field_idx {
                                            let mut curr_refs = builder_vec.start_vector();

                                            // pushes self ref to front of foreign's refs
                                            curr_refs.push(&item_key[..]);

                                            for curr_ref in root_vec
                                                .idx(ref_field.idx as usize)
                                                .as_vector()
                                                .iter()
                                            {
                                                let mut curr_ref_bytes = BytesMut::new();

                                                for byte in curr_ref.as_vector().iter() {
                                                    curr_ref_bytes.put_u8(byte.as_u8());
                                                }

                                                if curr_ref_bytes != item_key {
                                                    curr_refs.push(&curr_ref_bytes[..]);
                                                }
                                            }

                                            curr_refs.end_vector();
                                        } else {
                                            ref_field.kind.copy_to(
                                                &root_vec.idx(ref_field.idx as usize),
                                                &mut builder_vec,
                                            )?;
                                        }
                                    }

                                    builder_vec.end_vector();

                                    let updated_ref_item = builder.view();
                                    let ref_item_len = ref_item.len() as isize;

                                    access.put(
                                        &self.item_db,
                                        &ref_item_id[..],
                                        updated_ref_item,
                                        put::Flags::empty(),
                                    )?;

                                    inserts += 1;
                                    size += updated_ref_item.len() as isize - ref_item_len;
                                }

                                refs.end_vector();
                            // one-of-many (on another record)
                            } else if *ref_is_many {
                                let mut lookup = BytesMut::new();

                                lookup.put_u8(*ref_model_idx);
                                lookup.put_u8(0);

                                for uuid_byte in reader.as_vector().iter() {
                                    lookup.put_u8(uuid_byte.as_u8());
                                }

                                let ref_item_id =
                                    access.get::<[u8], [u8]>(&self.index_db, &lookup[..])?;

                                let ref_item_id = Bytes::copy_from_slice(ref_item_id);
                                item.push(&ref_item_id[..]);

                                // update foreign
                                let ref_item =
                                    access.get::<[u8], [u8]>(&self.item_db, &ref_item_id[..])?;

                                let root_vec = flexbuffers::Reader::get_root(ref_item)?.as_vector();
                                let mut builder = flexbuffers::Builder::new(
                                    flexbuffers::BuilderOptions::SHARE_NONE,
                                );
                                let mut builder_vec = builder.start_vector();

                                builder_vec.push(&lookup[2..18]);

                                for ref_field in ref_model_fields {
                                    if &ref_field.idx == ref_field_idx {
                                        let mut curr_refs = builder_vec.start_vector();

                                        // pushes self ref to front of foreign's refs
                                        curr_refs.push(&item_key[..]);

                                        for curr_ref in
                                            root_vec.idx(ref_field.idx as usize).as_vector().iter()
                                        {
                                            let mut curr_ref_bytes = BytesMut::new();

                                            for byte in curr_ref.as_vector().iter() {
                                                curr_ref_bytes.put_u8(byte.as_u8());
                                            }

                                            if curr_ref_bytes != item_key {
                                                curr_refs.push(&curr_ref_bytes[..]);
                                            }
                                        }

                                        curr_refs.end_vector();
                                    } else {
                                        ref_field.kind.copy_to(
                                            &root_vec.idx(ref_field.idx as usize),
                                            &mut builder_vec,
                                        )?;
                                    }
                                }

                                builder_vec.end_vector();

                                let updated_ref_item = builder.view();
                                let ref_item_len = ref_item.len() as isize;

                                access.put(
                                    &self.item_db,
                                    &ref_item_id[..],
                                    updated_ref_item,
                                    put::Flags::empty(),
                                )?;

                                inserts += 1;
                                size += updated_ref_item.len() as isize - ref_item_len;

                            // many-to-one
                            } else {
                                let empty = item.start_vector();
                                empty.end_vector();
                            }
                        }
                    } else {
                        if field.indexed == Some(true) {
                            let mut key = BytesMut::new();
                            key.put_u8(model_idx);
                            key.put_u8(field.idx);

                            match field.kind {
                                Kind::String | Kind::Url => {
                                    key.put(reader.as_str().as_bytes());
                                }
                                Kind::Uuid => {
                                    for uuid_byte in reader.as_vector().iter() {
                                        key.put_u8(uuid_byte.as_u8());
                                    }
                                }
                                _ => {
                                    return Err(format!("cannot index on {:?}", field.kind).into());
                                }
                            }

                            if access.get::<[u8], [u8]>(&self.index_db, &key[..]).is_ok() {
                                return Err("value has already been indexed".into());
                            }

                            access.put(
                                &self.index_db,
                                &key[..],
                                &item_key[..],
                                put::Flags::empty(),
                            )?;
                            inserts += 1;
                            size += key.len() as isize + item_key.len() as isize;
                        }

                        if field.queryable == Some(true) {
                            let mut key = BytesMut::new();
                            key.put_u8(model_idx);
                            key.put_u8(field.idx);

                            match &field.kind {
                                Kind::Bool => {
                                    if reader.as_bool() {
                                        key.put_u8(1);
                                    } else {
                                        key.put_u8(0);
                                    }
                                }
                                Kind::String | Kind::Url => key.put(reader.as_str().as_bytes()),
                                Kind::Uuid => {
                                    for uuid_byte in reader.as_vector().iter() {
                                        key.put_u8(uuid_byte.as_u8());
                                    }
                                }
                                Kind::Timestamp { unit } => match &unit {
                                    TimeUnit::Seconds => key.put_i64(reader.as_i64()),
                                },
                                Kind::U8 => key.put_u8(reader.as_u8()),
                                Kind::U16 => key.put_u16(reader.as_u16()),
                                Kind::U32 => key.put_u32(reader.as_u32()),
                                Kind::U64 => key.put_u64(reader.as_u64()),
                                Kind::I8 => key.put_i8(reader.as_i8()),
                                Kind::I16 => key.put_i16(reader.as_i16()),
                                Kind::I32 => key.put_i32(reader.as_i32()),
                                Kind::I64 => key.put_i64(reader.as_i64()),
                                Kind::F32 => key.put_f32(reader.as_f32()),
                                Kind::F64 => key.put_f64(reader.as_f64()),
                                _ => {
                                    return Err(format!("cannot query on {:?}", field.kind).into());
                                }
                            }

                            let mut builder =
                                flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
                            let mut builder_vec = builder.start_vector();

                            builder_vec.push(&item_key[..]);

                            let list_len = if let Ok(list) =
                                access.get::<[u8], [u8]>(&self.query_db, &key[..])
                            {
                                let root = flexbuffers::Reader::get_root(list)?;
                                for val in root.as_vector().iter() {
                                    builder_vec.push(
                                        &val.as_vector()
                                            .iter()
                                            .map(|v| v.as_u8())
                                            .collect::<smallvec::SmallVec<[u8; 9]>>()[..],
                                    );
                                }

                                list.len()
                            } else {
                                0
                            };

                            builder_vec.end_vector();

                            let updated_list = builder.view();

                            access.put(
                                &self.query_db,
                                &key[..],
                                updated_list,
                                put::Flags::empty(),
                            )?;
                            inserts += 1;
                            size += updated_list.len() as isize - list_len as isize;
                        }

                        if field.searchable == Some(true) {
                            if let Some((doc, schema, _index)) = &mut search {
                                let tantivy_field = schema.get_field(&field.idx.to_string())?;
                                add_field_to_doc_flexbuffer(doc, field, tantivy_field, &reader);
                            }
                        }

                        self.encrypt_compress_copy_to(&field, &reader, &mut item)?;
                    }
                }

                item.end_vector();

                let item = builder.view();

                access.put(&self.item_db, &item_key[..], item, put::Flags::empty())?;

                inserts += 1;
                size += (item_key.len() + item.len()) as isize;
            }

            txn.commit()?;

            if self.log_size {
                if size > 0 {
                    tracing::info!(inserts, size = %bytesize::ByteSize(size as u64));
                } else {
                    tracing::info!(
                        inserts,
                        size = format!("-{}", bytesize::ByteSize((size * -1) as u64))
                    );
                }
            } else {
                tracing::info!(inserts);
            }

            if let Some((doc, _schema, index)) = search {
                let mut index_writer: IndexWriter = index.writer(15_000_000)?;
                index_writer.add_document(doc)?;

                index_writer.commit()?;
            }

            Ok(uuid)
        } else {
            Err("no model at that index".into())
        }
    }

    #[instrument(skip(self, payload, model_idx, txn), fields(i, nm, uuid = Uuid::from_bytes(uuid).to_string()), err)]
    pub fn update_model(
        &self,
        model_idx: u8,
        uuid: [u8; 16],
        payload: &[u8],
        txn: Option<WriteTransaction<'_>>,
    ) -> Result<(), Box<dyn Error>> {
        if let Some(model) = self.model_configs.get(model_idx as usize) {
            let curr_span = tracing::Span::current();
            curr_span.record("i", &model.idx);
            curr_span.record("nm", &model.name);

            let root_vec = flexbuffers::Reader::get_root(payload)?.as_vector();

            let mut builder = flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
            let mut item = builder.start_vector();

            item.push(&uuid[..]);

            let mut index_key = BytesMut::new();

            index_key.put_u8(model_idx);
            index_key.put_u8(0);
            index_key.put(&uuid[..]);

            let mut search = None;
            let mut has_search_field_changes = false;

            let txn = match txn {
                Some(txn) => txn,
                None => WriteTransaction::new(self.env.clone())?,
            };

            {
                let mut access = txn.access();

                let item_key = access.get::<[u8], [u8]>(&self.index_db, &index_key[..])?;
                let item_key = Bytes::copy_from_slice(item_key);

                if let Some(searchable) = self.model_search_indexes.get(model_idx as usize) {
                    if let Some((schema, index, _reader)) = searchable {
                        let mut doc = TantivyDocument::default();
                        let id_field = schema.get_field("0")?;
                        doc.add_bytes(id_field, &item_key[..]);

                        search = Some((
                            doc,
                            schema,
                            index,
                            Term::from_field_bytes(id_field, &item_key[..]),
                        ))
                    }
                }

                let existing_item = access.get::<[u8], [u8]>(&self.item_db, &item_key[..])?;
                let existing_item = Bytes::copy_from_slice(existing_item);

                let existing_root_vec =
                    flexbuffers::Reader::get_root(&existing_item[..])?.as_vector();

                for field in &model.fields {
                    let reader = root_vec.idx(field.idx as usize - 1);
                    let existing_reader = existing_root_vec.idx(field.idx as usize);

                    if let Kind::Ref {
                        model: _,
                        field: _,
                        many,
                    } = &field.kind
                    {
                        if let Some((ref_model_idx, ref_field_idx, ref_model_fields, ref_is_many)) =
                            self.cross_refs.get(&(model_idx, field.idx))
                        {
                            // many-to-many
                            if many == &Some(true) && *ref_is_many {
                                let mut existing_ref_item_ids = HashSet::new();
                                let mut seen_ref_item_ids = HashSet::new();

                                for ref_reader in existing_reader.as_vector().iter() {
                                    let ref_item_id = ref_reader
                                        .as_vector()
                                        .iter()
                                        .map(|v| v.as_u8())
                                        .collect::<smallvec::SmallVec<[u8; 9]>>();

                                    existing_ref_item_ids
                                        .insert(Bytes::copy_from_slice(&ref_item_id[..]));
                                }

                                let mut refs = item.start_vector();
                                let mut seen_uuids = HashSet::new();

                                for uuid in reader.as_vector().iter() {
                                    let mut lookup = BytesMut::new();

                                    lookup.put_u8(*ref_model_idx);
                                    lookup.put_u8(0);

                                    for uuid_byte in uuid.as_vector().iter() {
                                        lookup.put_u8(uuid_byte.as_u8());
                                    }

                                    if seen_uuids.contains(&lookup[2..18]) {
                                        continue;
                                    } else {
                                        seen_uuids.insert(Bytes::copy_from_slice(&lookup[2..18]));
                                    }

                                    let ref_item_id =
                                        access.get::<[u8], [u8]>(&self.index_db, &lookup[..])?;
                                    let ref_item_id = Bytes::copy_from_slice(ref_item_id);

                                    refs.push(&ref_item_id[..]);
                                    seen_ref_item_ids.insert(ref_item_id.clone());

                                    if existing_ref_item_ids.contains(&ref_item_id) {
                                        continue;
                                    }

                                    // update foreign
                                    let ref_item = access
                                        .get::<[u8], [u8]>(&self.item_db, &ref_item_id[..])?;

                                    let root_vec =
                                        flexbuffers::Reader::get_root(ref_item)?.as_vector();
                                    let mut builder = flexbuffers::Builder::new(
                                        flexbuffers::BuilderOptions::SHARE_NONE,
                                    );
                                    let mut builder_vec = builder.start_vector();

                                    builder_vec.push(&lookup[2..18]);

                                    for ref_field in ref_model_fields {
                                        if &ref_field.idx == ref_field_idx {
                                            let mut curr_refs = builder_vec.start_vector();

                                            // pushes self ref to front of foreign's refs
                                            curr_refs.push(&item_key[..]);

                                            for curr_ref in root_vec
                                                .idx(ref_field.idx as usize)
                                                .as_vector()
                                                .iter()
                                            {
                                                let mut curr_ref_bytes = BytesMut::new();

                                                for byte in curr_ref.as_vector().iter() {
                                                    curr_ref_bytes.put_u8(byte.as_u8());
                                                }

                                                if curr_ref_bytes != item_key {
                                                    curr_refs.push(&curr_ref_bytes[..]);
                                                }
                                            }

                                            curr_refs.end_vector();
                                        } else {
                                            ref_field.kind.copy_to(
                                                &root_vec.idx(ref_field.idx as usize),
                                                &mut builder_vec,
                                            )?;
                                        }
                                    }

                                    builder_vec.end_vector();
                                    let updated_ref_item = builder.view();

                                    access.put(
                                        &self.item_db,
                                        &ref_item_id[..],
                                        updated_ref_item,
                                        put::Flags::empty(),
                                    )?;
                                }

                                let mut cleanup_ids = vec![];

                                for existing_id in existing_ref_item_ids {
                                    if !seen_ref_item_ids.contains(&existing_id) {
                                        cleanup_ids.push(existing_id);
                                    }
                                }

                                for cleanup_id in cleanup_ids {
                                    // update foreign
                                    let ref_item =
                                        access.get::<[u8], [u8]>(&self.item_db, &cleanup_id[..])?;

                                    let root_vec =
                                        flexbuffers::Reader::get_root(ref_item)?.as_vector();
                                    let mut builder = flexbuffers::Builder::new(
                                        flexbuffers::BuilderOptions::SHARE_NONE,
                                    );
                                    let mut builder_vec = builder.start_vector();

                                    builder_vec.push(
                                        &*root_vec
                                            .idx(0)
                                            .as_vector()
                                            .iter()
                                            .map(|v| v.as_u8())
                                            .collect::<smallvec::SmallVec<[u8; 16]>>(),
                                    );

                                    for ref_field in ref_model_fields {
                                        if &ref_field.idx == ref_field_idx {
                                            let mut curr_refs = builder_vec.start_vector();

                                            for curr_ref in root_vec
                                                .idx(ref_field.idx as usize)
                                                .as_vector()
                                                .iter()
                                            {
                                                let mut curr_ref_bytes = BytesMut::new();

                                                for byte in curr_ref.as_vector().iter() {
                                                    curr_ref_bytes.put_u8(byte.as_u8());
                                                }

                                                if curr_ref_bytes != item_key {
                                                    curr_refs.push(&curr_ref_bytes[..]);
                                                }
                                            }

                                            curr_refs.end_vector();
                                        } else {
                                            ref_field.kind.copy_to(
                                                &root_vec.idx(ref_field.idx as usize),
                                                &mut builder_vec,
                                            )?;
                                        }
                                    }

                                    builder_vec.end_vector();
                                    let updated_ref_item = builder.view();

                                    access.put(
                                        &self.item_db,
                                        &cleanup_id[..],
                                        updated_ref_item,
                                        put::Flags::empty(),
                                    )?;
                                }

                                refs.end_vector();

                            // one-of-many (on another record)
                            } else if *ref_is_many {
                                let mut uuid_bytes = BytesMut::new();
                                let mut lookup = BytesMut::new();

                                lookup.put_u8(*ref_model_idx);
                                lookup.put_u8(0);

                                for uuid_byte in reader.as_vector().iter() {
                                    lookup.put_u8(uuid_byte.as_u8());
                                    uuid_bytes.put_u8(uuid_byte.as_u8());
                                }

                                let ref_item_id =
                                    access.get::<[u8], [u8]>(&self.index_db, &lookup[..])?;

                                let existing_ref_item_id = existing_reader
                                    .as_vector()
                                    .iter()
                                    .map(|v| v.as_u8())
                                    .collect::<smallvec::SmallVec<[u8; 9]>>();

                                if ref_item_id != &*existing_ref_item_id {
                                    let ref_item_id = Bytes::copy_from_slice(ref_item_id);

                                    let existing_ref_item = access.get::<[u8], [u8]>(
                                        &self.item_db,
                                        &existing_ref_item_id[..],
                                    )?;
                                    let ref_item = access
                                        .get::<[u8], [u8]>(&self.item_db, &ref_item_id[..])?;

                                    let existing_root_vec =
                                        flexbuffers::Reader::get_root(existing_ref_item)?
                                            .as_vector();
                                    let mut existing_builder = flexbuffers::Builder::new(
                                        flexbuffers::BuilderOptions::SHARE_NONE,
                                    );
                                    let mut existing_builder_vec = existing_builder.start_vector();
                                    existing_builder_vec.push(
                                        &*existing_root_vec
                                            .idx(0)
                                            .as_vector()
                                            .iter()
                                            .map(|v| v.as_u8())
                                            .collect::<smallvec::SmallVec<[u8; 16]>>(),
                                    );

                                    let root_vec =
                                        flexbuffers::Reader::get_root(ref_item)?.as_vector();
                                    let mut builder = flexbuffers::Builder::new(
                                        flexbuffers::BuilderOptions::SHARE_NONE,
                                    );
                                    let mut builder_vec = builder.start_vector();
                                    builder_vec.push(&uuid_bytes[..]);

                                    for ref_field in ref_model_fields {
                                        if &ref_field.idx == ref_field_idx {
                                            let mut existing_curr_refs =
                                                existing_builder_vec.start_vector();

                                            for curr_ref in existing_root_vec
                                                .idx(ref_field.idx as usize)
                                                .as_vector()
                                                .iter()
                                            {
                                                let mut curr_ref_bytes = BytesMut::new();

                                                for byte in curr_ref.as_vector().iter() {
                                                    curr_ref_bytes.put_u8(byte.as_u8());
                                                }

                                                if curr_ref_bytes != item_key {
                                                    existing_curr_refs.push(&curr_ref_bytes[..]);
                                                }
                                            }

                                            existing_curr_refs.end_vector();

                                            let mut curr_refs = builder_vec.start_vector();

                                            // pushes self ref to front of foreign's refs
                                            curr_refs.push(&item_key[..]);

                                            for curr_ref in root_vec
                                                .idx(ref_field.idx as usize)
                                                .as_vector()
                                                .iter()
                                            {
                                                let mut curr_ref_bytes = BytesMut::new();

                                                for byte in curr_ref.as_vector().iter() {
                                                    curr_ref_bytes.put_u8(byte.as_u8());
                                                }

                                                if curr_ref_bytes != item_key {
                                                    curr_refs.push(&curr_ref_bytes[..]);
                                                }
                                            }

                                            curr_refs.end_vector();
                                        } else {
                                            ref_field.kind.copy_to(
                                                &root_vec.idx(ref_field.idx as usize),
                                                &mut builder_vec,
                                            )?;
                                            ref_field.kind.copy_to(
                                                &existing_root_vec.idx(ref_field.idx as usize),
                                                &mut existing_builder_vec,
                                            )?;
                                        }
                                    }

                                    builder_vec.end_vector();
                                    existing_builder_vec.end_vector();

                                    let updated_ref_item = builder.view();
                                    let updated_existing_ref_item = existing_builder.view();

                                    access.put(
                                        &self.item_db,
                                        &existing_ref_item_id[..],
                                        updated_existing_ref_item,
                                        put::Flags::empty(),
                                    )?;
                                    access.put(
                                        &self.item_db,
                                        &ref_item_id[..],
                                        updated_ref_item,
                                        put::Flags::empty(),
                                    )?;
                                } else {
                                    item.push(&existing_ref_item_id[..]);
                                }

                            // many-to-one
                            } else {
                                // preserve existing as children dictate / self-assign to parent

                                let mut ref_ids = item.start_vector();

                                for ref_id_bytes in existing_reader.as_vector().iter() {
                                    let ref_id = ref_id_bytes
                                        .as_vector()
                                        .iter()
                                        .map(|v| v.as_u8())
                                        .collect::<smallvec::SmallVec<[u8; 9]>>();
                                    ref_ids.push(&*ref_id);
                                }

                                ref_ids.end_vector();
                            }
                        }
                    } else {
                        if field.indexed == Some(true) {
                            let mut key = BytesMut::new();
                            key.put_u8(model_idx);
                            key.put_u8(field.idx);

                            let mut existing_key = BytesMut::new();
                            key.put_u8(model_idx);
                            key.put_u8(field.idx);

                            match field.kind {
                                Kind::String | Kind::Url => {
                                    key.put(reader.as_str().as_bytes());
                                    existing_key.put(existing_reader.as_str().as_bytes());
                                }
                                Kind::Uuid => {
                                    for uuid_byte in reader.as_vector().iter() {
                                        key.put_u8(uuid_byte.as_u8());
                                    }
                                    for uuid_byte in existing_reader.as_vector().iter() {
                                        existing_key.put_u8(uuid_byte.as_u8());
                                    }
                                }
                                _ => {
                                    return Err(format!("cannot index on {:?}", field.kind).into());
                                }
                            }

                            if key != existing_key {
                                if access.get::<[u8], [u8]>(&self.index_db, &key[..]).is_ok() {
                                    return Err("value has already been indexed".into());
                                }

                                access.put(
                                    &self.index_db,
                                    &key[..],
                                    &item_key[..],
                                    put::Flags::empty(),
                                )?;

                                access.del_key(&self.index_db, &existing_key[..])?;
                            }
                        }

                        if field.queryable == Some(true) {
                            let mut key = BytesMut::new();
                            key.put_u8(model_idx);
                            key.put_u8(field.idx);

                            let mut existing_key = BytesMut::new();
                            key.put_u8(model_idx);
                            key.put_u8(field.idx);

                            match &field.kind {
                                Kind::Bool => {
                                    if reader.as_bool() {
                                        key.put_u8(1);
                                    } else {
                                        key.put_u8(0);
                                    }

                                    if existing_reader.as_bool() {
                                        existing_key.put_u8(1);
                                    } else {
                                        existing_key.put_u8(0);
                                    }
                                }
                                Kind::String | Kind::Url => {
                                    key.put(reader.as_str().as_bytes());
                                    existing_key.put(existing_reader.as_str().as_bytes());
                                }
                                Kind::Uuid => {
                                    for uuid_byte in reader.as_vector().iter() {
                                        key.put_u8(uuid_byte.as_u8());
                                    }
                                    for uuid_byte in existing_reader.as_vector().iter() {
                                        existing_key.put_u8(uuid_byte.as_u8());
                                    }
                                }
                                Kind::Timestamp { unit } => match &unit {
                                    TimeUnit::Seconds => {
                                        key.put_i64(reader.as_i64());
                                        existing_key.put_i64(existing_reader.as_i64());
                                    }
                                },
                                Kind::U8 => {
                                    key.put_u8(reader.as_u8());
                                    existing_key.put_u8(existing_reader.as_u8());
                                }
                                Kind::U16 => {
                                    key.put_u16(reader.as_u16());
                                    existing_key.put_u16(existing_reader.as_u16());
                                }
                                Kind::U32 => {
                                    key.put_u32(reader.as_u32());
                                    existing_key.put_u32(existing_reader.as_u32());
                                }
                                Kind::U64 => {
                                    key.put_u64(reader.as_u64());
                                    existing_key.put_u64(existing_reader.as_u64());
                                }
                                Kind::I8 => {
                                    key.put_i8(reader.as_i8());
                                    existing_key.put_i8(existing_reader.as_i8());
                                }
                                Kind::I16 => {
                                    key.put_i16(reader.as_i16());
                                    existing_key.put_i16(existing_reader.as_i16());
                                }
                                Kind::I32 => {
                                    key.put_i32(reader.as_i32());
                                    existing_key.put_i32(existing_reader.as_i32());
                                }
                                Kind::I64 => {
                                    key.put_i64(reader.as_i64());
                                    existing_key.put_i64(existing_reader.as_i64());
                                }
                                Kind::F32 => {
                                    key.put_f32(reader.as_f32());
                                    existing_key.put_f32(existing_reader.as_f32());
                                }
                                Kind::F64 => {
                                    key.put_f64(reader.as_f64());
                                    existing_key.put_f64(existing_reader.as_f64());
                                }
                                _ => {
                                    return Err(format!("cannot query on {:?}", field.kind).into());
                                }
                            }

                            if key != existing_key {
                                // remove existing
                                let mut builder = flexbuffers::Builder::new(
                                    flexbuffers::BuilderOptions::SHARE_NONE,
                                );
                                let mut builder_vec = builder.start_vector();

                                if let Ok(list) =
                                    access.get::<[u8], [u8]>(&self.query_db, &existing_key[..])
                                {
                                    let root = flexbuffers::Reader::get_root(list)?;

                                    for val in root.as_vector().iter() {
                                        let key = val
                                            .as_vector()
                                            .iter()
                                            .map(|v| v.as_u8())
                                            .collect::<smallvec::SmallVec<[u8; 9]>>();

                                        if &key[..] != &item_key[..] {
                                            builder_vec.push(&key[..]);
                                        }
                                    }
                                }

                                builder_vec.end_vector();

                                let updated_list = builder.view();

                                access.put(
                                    &self.query_db,
                                    &existing_key[..],
                                    updated_list,
                                    put::Flags::empty(),
                                )?;

                                // add to new
                                let mut builder = flexbuffers::Builder::new(
                                    flexbuffers::BuilderOptions::SHARE_NONE,
                                );
                                let mut builder_vec = builder.start_vector();

                                builder_vec.push(&item_key[..]);

                                if let Ok(list) = access.get::<[u8], [u8]>(&self.query_db, &key[..])
                                {
                                    let root = flexbuffers::Reader::get_root(list)?;
                                    for val in root.as_vector().iter() {
                                        builder_vec.push(
                                            &val.as_vector()
                                                .iter()
                                                .map(|v| v.as_u8())
                                                .collect::<smallvec::SmallVec<[u8; 9]>>()[..],
                                        );
                                    }
                                }

                                builder_vec.end_vector();

                                let updated_list = builder.view();

                                access.put(
                                    &self.query_db,
                                    &key[..],
                                    updated_list,
                                    put::Flags::empty(),
                                )?;
                            }
                        }

                        if field.searchable == Some(true) {
                            if let Some((doc, schema, _index, _term)) = &mut search {
                                let tantivy_field = schema.get_field(&field.idx.to_string())?;
                                add_field_to_doc_flexbuffer(doc, field, tantivy_field, &reader);
                            }

                            if field_to_bytes(&field, &reader)
                                != field_to_bytes(&field, &existing_reader)
                            {
                                has_search_field_changes = true;
                            }
                        }

                        self.encrypt_compress_copy_to(&field, &reader, &mut item)?;
                    }
                }

                item.end_vector();

                access.put(
                    &self.item_db,
                    &item_key[..],
                    builder.view(),
                    put::Flags::empty(),
                )?;
            }

            txn.commit()?;

            if has_search_field_changes {
                if let Some((doc, _schema, index, del_term)) = search {
                    let mut index_writer: IndexWriter = index.writer(15_000_000)?;

                    index_writer.delete_term(del_term);
                    index_writer.add_document(doc)?;

                    index_writer.commit()?;
                }
            }
        }

        Ok(())
    }

    fn build_item(
        &self,
        model_config: &ModelConfig,
        access: &Accessor,
        item_key: &[u8],
        item_vec: &mut flexbuffers::VectorBuilder,
        ref_depth: &RefDepth,
        mut count: usize,
    ) -> Result<usize, Box<dyn Error>> {
        let item = match access {
            Accessor::Write(access) => access.get::<[u8], [u8]>(&self.item_db, item_key)?,
            Accessor::Const(access) => access.get::<[u8], [u8]>(&self.item_db, item_key)?,
        };

        let root_vec = flexbuffers::Reader::get_root(item)?.as_vector();

        let mut item_uuid = BytesMut::new();

        for uuid_byte in root_vec.idx(0).as_vector().iter() {
            item_uuid.put_u8(uuid_byte.as_u8())
        }

        item_vec.push(&item_uuid[..]);

        for field in &model_config.fields {
            match &field.kind {
                Kind::Ref {
                    model,
                    field: _,
                    many,
                } => {
                    if let Some(((field_idx, limit, cursor), ref_depth)) =
                        ref_depth.0.iter().find(|v| v.0.0 == field.idx)
                    {
                        if let Some(model_config) = self.model_config_map.get(model) {
                            if many == &Some(true) {
                                let mut skip_key = match cursor {
                                    Some(cursor) => {
                                        let mut index_key = BytesMut::new();

                                        index_key.put_u8(model_config.idx);
                                        index_key.put_u8(0);
                                        index_key.put(&cursor[..]);

                                        let item_key = match access {
                                            Accessor::Write(access) => access.get::<[u8], [u8]>(
                                                &self.index_db,
                                                &index_key[..],
                                            )?,
                                            Accessor::Const(access) => access.get::<[u8], [u8]>(
                                                &self.index_db,
                                                &index_key[..],
                                            )?,
                                        };
                                        Some(item_key)
                                    }
                                    None => None,
                                };

                                let mut limit = *limit as usize;
                                let mut ref_list_vec = item_vec.start_vector();

                                for ref_id in root_vec.idx(*field_idx as usize).as_vector().iter() {
                                    if limit == 0 {
                                        break;
                                    }

                                    let mut ref_id_bytes = BytesMut::new();

                                    for ref_id_byte in ref_id.as_vector().iter() {
                                        ref_id_bytes.put_u8(ref_id_byte.as_u8());
                                    }

                                    if let Some(sk) = skip_key {
                                        if sk == &ref_id_bytes[..] {
                                            skip_key = None;
                                        }

                                        continue;
                                    };

                                    let mut ref_vec = ref_list_vec.start_vector();

                                    count = self.build_item(
                                        model_config,
                                        access,
                                        &ref_id_bytes[..],
                                        &mut ref_vec,
                                        ref_depth,
                                        count,
                                    )?;

                                    ref_vec.end_vector();

                                    limit -= 1;
                                }

                                ref_list_vec.end_vector();
                            } else {
                                if *limit > 0 {
                                    let mut ref_id_bytes = BytesMut::new();

                                    for ref_id_byte in
                                        root_vec.idx(*field_idx as usize).as_vector().iter()
                                    {
                                        ref_id_bytes.put_u8(ref_id_byte.as_u8());
                                    }

                                    let mut ref_vec = item_vec.start_vector();

                                    count = self.build_item(
                                        model_config,
                                        access,
                                        &ref_id_bytes[..],
                                        &mut ref_vec,
                                        ref_depth,
                                        count,
                                    )?;

                                    ref_vec.end_vector();
                                } else {
                                    item_vec.push(());
                                }
                            }
                        }
                    } else {
                        item_vec.push(());
                    }
                }
                _ => {
                    if field.encrypted == Some(true) {
                        let cipher = XChaCha20Poly1305::new(&self.encryption_key.into());
                        let bytes = root_vec.idx(field.idx as usize).as_vector().iter();
                        let len = bytes.len() - 24;

                        let mut ciphertext = Vec::with_capacity(len);
                        let mut nonce = smallvec::SmallVec::<[u8; 24]>::new();

                        for (i, byte) in bytes.enumerate() {
                            if i < len {
                                ciphertext.push(byte.as_u8());
                            } else {
                                nonce.push(byte.as_u8());
                            }
                        }

                        let nonce = XNonce::from_slice(&nonce[..]);

                        match cipher.decrypt(&nonce, &ciphertext[..]) {
                            Ok(plaintext) => {
                                if field.compressed == Some(true) {
                                    let decompressed =
                                        zstd::stream::decode_all(std::io::Cursor::new(plaintext))?;
                                    push_field_from_bytes(field, &decompressed, item_vec)?;
                                } else {
                                    push_field_from_bytes(field, &plaintext, item_vec)?;
                                }
                            }
                            Err(err) => tracing::error!(%err),
                        }
                    } else {
                        if field.compressed == Some(true) {
                            let bytes = root_vec
                                .idx(field.idx as usize)
                                .as_vector()
                                .iter()
                                .map(|v| v.as_u8())
                                .collect::<Vec<u8>>();
                            let decompressed =
                                zstd::stream::decode_all(std::io::Cursor::new(bytes))?;

                            push_field_from_bytes(field, &decompressed, item_vec)?;
                        } else {
                            field
                                .kind
                                .copy_to(&root_vec.idx(field.idx as usize), item_vec)?;
                        }
                    }
                }
            }
        }

        Ok(count + 1)
    }

    #[instrument(
        skip(self, index_val, field_idx, model_idx, ref_depth, txn),
        fields(i, nm),
        err
    )]
    pub fn get_model(
        &self,
        model_idx: u8,
        field_idx: u8,
        index_val: &[u8],
        ref_depth: &RefDepth,
        txn: Option<WriteTransaction<'_>>,
    ) -> Result<Bytes, Box<dyn Error>> {
        if let Some(model_config) = self.model_configs.get(model_idx as usize) {
            let curr_span = tracing::Span::current();
            curr_span.record("i", &model_config.idx);
            curr_span.record("nm", &model_config.name);

            if let Some(idx) = (field_idx as usize).checked_sub(1) {
                if let Some(field) = model_config.fields.get(idx) {
                    match field.kind {
                        Kind::String | Kind::Url => tracing::info!(
                            f = field.idx,
                            nm = field.name,
                            v = std::str::from_utf8(index_val)?
                        ),
                        Kind::Uuid => {
                            if index_val.len() == 16 {
                                let uuid: [u8; 16] = index_val[0..16].try_into()?;
                                tracing::info!(
                                    f = field.idx,
                                    nm = field.name,
                                    v = Uuid::from_bytes(uuid).to_string()
                                )
                            } else {
                                return Err("uuid is not 16 bytes".into());
                            }
                        }
                        _ => {
                            tracing::error!("kind {:?} not yet supported as indexable", field.kind)
                        }
                    }
                } else {
                    return Err(
                        format!("no field for idx {} on model {}", field_idx, model_idx).into(),
                    );
                }
            } else {
                if index_val.len() == 16 {
                    let uuid: [u8; 16] = index_val[0..16].try_into()?;
                    tracing::info!(f = 0, nm = "uuid", v = Uuid::from_bytes(uuid).to_string())
                } else {
                    return Err("uuid is not 16 bytes".into());
                }
            };

            let mut index_key = BytesMut::new();

            index_key.put_u8(model_idx);
            index_key.put_u8(field_idx);
            index_key.put(index_val);

            let mut result_builder =
                flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
            let mut item_vec = result_builder.start_vector();

            let txn = match &txn {
                Some(txn) => Transaction::Write(txn),
                None => Transaction::Read(&ReadTransaction::new(self.env.clone())?),
            };

            let count: usize;

            match txn {
                Transaction::Write(txn) => {
                    let access = txn.access();

                    let item_key = access.get::<[u8], [u8]>(&self.index_db, &index_key[..])?;

                    count = self.build_item(
                        model_config,
                        &Accessor::Write(&access),
                        item_key,
                        &mut item_vec,
                        ref_depth,
                        0,
                    )?;
                }
                Transaction::Read(txn) => {
                    let access = txn.access();

                    let item_key = access.get::<[u8], [u8]>(&self.index_db, &index_key[..])?;

                    count = self.build_item(
                        model_config,
                        &Accessor::Const(&access),
                        item_key,
                        &mut item_vec,
                        ref_depth,
                        0,
                    )?;
                }
            }

            tracing::info!(ct = count);
            item_vec.end_vector();

            Ok(Bytes::copy_from_slice(result_builder.view()))
        } else {
            return Err(format!("no model for idx {}", model_idx).into());
        }
    }

    fn get_for_keys(
        &self,
        model_config: &ModelConfig,
        access: &Accessor,
        keys: &[u8],
        result: &mut flexbuffers::VectorBuilder,
        ref_depth: &RefDepth,
        mut count: usize,
    ) -> Result<usize, Box<dyn Error>> {
        let root = flexbuffers::Reader::get_root(keys)?;

        for key in root.as_vector().iter() {
            let mut item_key = BytesMut::new();

            for item_key_byte in key.as_vector().iter() {
                item_key.put_u8(item_key_byte.as_u8());
            }

            let mut item_vec = result.start_vector();
            count = self.build_item(
                model_config,
                &access,
                &item_key[..],
                &mut item_vec,
                ref_depth,
                count,
            )?;

            item_vec.end_vector();
        }

        Ok(count)
    }

    #[instrument(
        skip(self, value, field_idx, model_idx, expression, ref_depth, txn),
        fields(i, nm),
        err
    )]
    pub fn query_model(
        &self,
        model_idx: u8,
        field_idx: u8,
        expression: u8,
        value: &[u8],
        ref_depth: &RefDepth,
        txn: Option<WriteTransaction<'_>>,
    ) -> Result<Bytes, Box<dyn Error>> {
        if let Some(model_config) = self.model_configs.get(model_idx as usize) {
            let curr_span = tracing::Span::current();
            curr_span.record("i", &model_config.idx);
            curr_span.record("nm", &model_config.name);

            let exp = match expression {
                0 => "gte",
                1 => "lte",
                2 => "eq",
                3 => "gt",
                4 => "lt",
                5 => "begins_with",
                _ => return Err(format!("invalid expression {}", expression).into()),
            };

            if let Some(idx) = (field_idx as usize).checked_sub(1) {
                if let Some(field) = model_config.fields.get(idx) {
                    match &field.kind {
                        Kind::Bool => {
                            if value.len() != 1 {
                                return Err("invalid boolean".into());
                            }
                            tracing::info!(f = field.idx, nm = field.name, exp, v = value[0] == 1,);
                        }
                        Kind::String | Kind::Url => tracing::info!(
                            f = field.idx,
                            nm = field.name,
                            exp,
                            v = std::str::from_utf8(value)?
                        ),
                        Kind::Uuid => {
                            if value.len() == 16 {
                                let uuid: [u8; 16] = value[0..16].try_into()?;
                                tracing::info!(
                                    f = field.idx,
                                    nm = field.name,
                                    exp,
                                    v = Uuid::from_bytes(uuid).to_string()
                                )
                            } else {
                                return Err("uuid value is not 16 bytes".into());
                            }
                        }
                        Kind::Timestamp { unit } => match &unit {
                            TimeUnit::Seconds => {
                                tracing::info!(
                                    f = field.idx,
                                    nm = field.name,
                                    exp,
                                    v = i64::from_be_bytes(value[..].try_into()?)
                                )
                            }
                        },
                        Kind::I8 => tracing::info!(
                            f = field.idx,
                            nm = field.name,
                            exp,
                            v = i8::from_be_bytes(value[..].try_into()?)
                        ),
                        Kind::I16 => tracing::info!(
                            f = field.idx,
                            nm = field.name,
                            exp,
                            v = i16::from_be_bytes(value[..].try_into()?)
                        ),
                        Kind::I32 => tracing::info!(
                            f = field.idx,
                            nm = field.name,
                            exp,
                            v = i32::from_be_bytes(value[..].try_into()?)
                        ),
                        Kind::I64 => tracing::info!(
                            f = field.idx,
                            nm = field.name,
                            exp,
                            v = i64::from_be_bytes(value[..].try_into()?)
                        ),
                        Kind::U8 => tracing::info!(
                            f = field.idx,
                            nm = field.name,
                            exp,
                            v = u8::from_be_bytes(value[..].try_into()?)
                        ),
                        Kind::U16 => tracing::info!(
                            f = field.idx,
                            nm = field.name,
                            exp,
                            v = u16::from_be_bytes(value[..].try_into()?)
                        ),
                        Kind::U32 => tracing::info!(
                            f = field.idx,
                            nm = field.name,
                            exp,
                            v = u32::from_be_bytes(value[..].try_into()?)
                        ),
                        Kind::U64 => tracing::info!(
                            f = field.idx,
                            nm = field.name,
                            exp,
                            v = u64::from_be_bytes(value[..].try_into()?)
                        ),
                        Kind::F32 => tracing::info!(
                            f = field.idx,
                            nm = field.name,
                            exp,
                            v = f32::from_be_bytes(value[..].try_into()?)
                        ),
                        Kind::F64 => tracing::info!(
                            f = field.idx,
                            nm = field.name,
                            exp,
                            v = f64::from_be_bytes(value[..].try_into()?)
                        ),
                        _ => {
                            tracing::error!("kind {:?} not yet supported as queryable", field.kind)
                        }
                    }
                } else {
                    return Err(
                        format!("no field for idx {} on model {}", field_idx, model_idx).into(),
                    );
                }
            } else {
                if value.len() == 16 {
                    let uuid: [u8; 16] = value[0..16].try_into()?;
                    tracing::info!(
                        f = 0,
                        nm = "uuid",
                        exp,
                        v = Uuid::from_bytes(uuid).to_string()
                    )
                } else {
                    return Err("uuid value is not 16 bytes".into());
                }
            };

            let mut query_key = BytesMut::new();

            query_key.put_u8(model_idx);
            query_key.put_u8(field_idx);
            query_key.put(value);

            let mut count = 0;

            let mut builder = flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
            let mut result = builder.start_vector();

            let txn = match &txn {
                Some(txn) => Transaction::Write(txn),
                None => Transaction::Read(&ReadTransaction::new(self.env.clone())?),
            };

            match expression {
                // gte / gt
                0 | 3 => match txn {
                    Transaction::Write(txn) => {
                        let access = txn.access();

                        let mut cursor = txn.cursor(self.index_db.clone())?;
                        let (qk, keys) = cursor.seek_range_k(&access, &query_key[..])?;

                        if expression == 0 || qk != &query_key[..] {
                            if qk[0] == model_idx && qk[1] == field_idx {
                                count = self.get_for_keys(
                                    model_config,
                                    &Accessor::Write(&access),
                                    keys,
                                    &mut result,
                                    ref_depth,
                                    count,
                                )?;
                            }
                        }

                        loop {
                            if let Ok((qk, keys)) = cursor.next::<[u8], [u8]>(&access) {
                                if qk[0] == model_idx && qk[1] == field_idx {
                                    count = self.get_for_keys(
                                        model_config,
                                        &Accessor::Write(&access),
                                        keys,
                                        &mut result,
                                        ref_depth,
                                        count,
                                    )?;
                                }
                            }
                        }
                    }
                    Transaction::Read(txn) => {
                        let access = txn.access();

                        let mut cursor = txn.cursor(self.index_db.clone())?;
                        let (qk, keys) = cursor.seek_range_k(&access, &query_key[..])?;

                        if expression == 0 || qk != &query_key[..] {
                            if qk[0] == model_idx && qk[1] == field_idx {
                                count = self.get_for_keys(
                                    model_config,
                                    &Accessor::Const(&access),
                                    keys,
                                    &mut result,
                                    ref_depth,
                                    count,
                                )?;
                            }
                        }

                        loop {
                            if let Ok((qk, keys)) = cursor.next::<[u8], [u8]>(&access) {
                                if qk[0] == model_idx && qk[1] == field_idx {
                                    count = self.get_for_keys(
                                        model_config,
                                        &Accessor::Const(&access),
                                        keys,
                                        &mut result,
                                        ref_depth,
                                        count,
                                    )?;
                                }
                            }
                        }
                    }
                },
                // lte / lt
                1 | 4 => match txn {
                    Transaction::Write(txn) => {
                        let access = txn.access();

                        let mut cursor = txn.cursor(self.index_db.clone())?;
                        let (qk, keys) = cursor.seek_range_k(&access, &query_key[..])?;

                        if expression == 1 && qk == &query_key[..] {
                            count = self.get_for_keys(
                                model_config,
                                &Accessor::Write(&access),
                                keys,
                                &mut result,
                                ref_depth,
                                count,
                            )?;
                        }

                        loop {
                            if let Ok((qk, keys)) = cursor.prev::<[u8], [u8]>(&access) {
                                if qk[0] == model_idx && qk[1] == field_idx {
                                    count = self.get_for_keys(
                                        model_config,
                                        &Accessor::Write(&access),
                                        keys,
                                        &mut result,
                                        ref_depth,
                                        count,
                                    )?;
                                }
                            }
                        }
                    }
                    Transaction::Read(txn) => {
                        let access = txn.access();

                        let mut cursor = txn.cursor(self.index_db.clone())?;
                        let (qk, keys) = cursor.seek_range_k(&access, &query_key[..])?;

                        if expression == 1 && qk == &query_key[..] {
                            count = self.get_for_keys(
                                model_config,
                                &Accessor::Const(&access),
                                keys,
                                &mut result,
                                ref_depth,
                                count,
                            )?;
                        }

                        loop {
                            if let Ok((qk, keys)) = cursor.prev::<[u8], [u8]>(&access) {
                                if qk[0] == model_idx && qk[1] == field_idx {
                                    count = self.get_for_keys(
                                        model_config,
                                        &Accessor::Const(&access),
                                        keys,
                                        &mut result,
                                        ref_depth,
                                        count,
                                    )?;
                                }
                            }
                        }
                    }
                },
                // eq
                2 => match txn {
                    Transaction::Write(txn) => {
                        let access = txn.access();
                        if let Ok(keys) = access.get::<[u8], [u8]>(&self.query_db, &query_key[..]) {
                            count = self.get_for_keys(
                                model_config,
                                &Accessor::Write(&access),
                                keys,
                                &mut result,
                                ref_depth,
                                count,
                            )?;
                        }
                    }
                    Transaction::Read(txn) => {
                        let access = txn.access();
                        if let Ok(keys) = access.get::<[u8], [u8]>(&self.query_db, &query_key[..]) {
                            count = self.get_for_keys(
                                model_config,
                                &Accessor::Const(&access),
                                keys,
                                &mut result,
                                ref_depth,
                                count,
                            )?;
                        }
                    }
                },
                // begins_with
                5 => {
                    let query_key_len = query_key.len();

                    match txn {
                        Transaction::Write(txn) => {
                            let access = txn.access();

                            let mut cursor = txn.cursor(self.index_db.clone())?;
                            let (qk, keys) = cursor.seek_range_k(&access, &query_key[..])?;

                            if qk[0] == model_idx
                                && qk[1] == field_idx
                                && qk.len() >= query_key_len
                                && &qk[..query_key_len] == &query_key[..]
                            {
                                count = self.get_for_keys(
                                    model_config,
                                    &Accessor::Write(&access),
                                    keys,
                                    &mut result,
                                    ref_depth,
                                    count,
                                )?;
                            }

                            loop {
                                if let Ok((qk, keys)) = cursor.next::<[u8], [u8]>(&access) {
                                    if qk[0] == model_idx
                                        && qk[1] == field_idx
                                        && qk.len() >= query_key_len
                                        && &qk[..query_key_len] == &query_key[..]
                                    {
                                        count = self.get_for_keys(
                                            model_config,
                                            &Accessor::Write(&access),
                                            keys,
                                            &mut result,
                                            ref_depth,
                                            count,
                                        )?;
                                    }
                                }
                            }
                        }
                        Transaction::Read(txn) => {
                            let access = txn.access();

                            let mut cursor = txn.cursor(self.index_db.clone())?;
                            let (qk, keys) = cursor.seek_range_k(&access, &query_key[..])?;

                            if qk[0] == model_idx
                                && qk[1] == field_idx
                                && qk.len() >= query_key_len
                                && &qk[..query_key_len] == &query_key[..]
                            {
                                count = self.get_for_keys(
                                    model_config,
                                    &Accessor::Const(&access),
                                    keys,
                                    &mut result,
                                    ref_depth,
                                    count,
                                )?;
                            }

                            loop {
                                if let Ok((qk, keys)) = cursor.next::<[u8], [u8]>(&access) {
                                    if qk[0] == model_idx
                                        && qk[1] == field_idx
                                        && qk.len() >= query_key_len
                                        && &qk[..query_key_len] == &query_key[..]
                                    {
                                        count = self.get_for_keys(
                                            model_config,
                                            &Accessor::Const(&access),
                                            keys,
                                            &mut result,
                                            ref_depth,
                                            count,
                                        )?;
                                    }
                                }
                            }
                        }
                    }
                }
                _ => {}
            }

            result.end_vector();
            tracing::info!(ct = count);

            Ok(Bytes::copy_from_slice(builder.view()))
        } else {
            return Err(format!("no model for idx {}", model_idx).into());
        }
    }

    #[instrument(
        skip(self, value, model_idx, field_idx, ref_depth, txn),
        fields(i, nm),
        err
    )]
    pub fn search_model(
        &self,
        model_idx: u8,
        field_idx: u8,
        value: &[u8],
        ref_depth: &RefDepth,
        txn: Option<WriteTransaction<'_>>,
    ) -> Result<Bytes, Box<dyn Error>> {
        if let Some(model_config) = self.model_configs.get(model_idx as usize) {
            let curr_span = tracing::Span::current();
            curr_span.record("i", &model_config.idx);
            curr_span.record("nm", &model_config.name);

            let mut count = 0;

            if let Some(searchable) = self.model_search_indexes.get(model_idx as usize) {
                if let Some((schema, _index, reader)) = searchable {
                    let field_kind: Kind;

                    if let Some(idx) = (field_idx as usize).checked_sub(1) {
                        if let Some(field) = model_config.fields.get(idx) {
                            match &field.kind {
                                Kind::Bool => {
                                    if value.len() != 1 {
                                        return Err("invalid boolean".into());
                                    }
                                    tracing::info!(
                                        f = field.idx,
                                        nm = field.name,
                                        v = value[0] == 1,
                                    );
                                }
                                Kind::String | Kind::Url | Kind::Json | Kind::Markdown => {
                                    tracing::info!(
                                        f = field.idx,
                                        nm = field.name,
                                        v = std::str::from_utf8(value)?
                                    )
                                }
                                Kind::Uuid => {
                                    if value.len() == 16 {
                                        let uuid: [u8; 16] = value[0..16].try_into()?;
                                        tracing::info!(
                                            f = field.idx,
                                            nm = field.name,
                                            v = Uuid::from_bytes(uuid).to_string()
                                        )
                                    } else {
                                        return Err("uuid value is not 16 bytes".into());
                                    }
                                }
                                Kind::Timestamp { unit } => match &unit {
                                    TimeUnit::Seconds => {
                                        tracing::info!(
                                            f = field.idx,
                                            nm = field.name,
                                            v = i64::from_be_bytes(value[..].try_into()?)
                                        )
                                    }
                                },
                                Kind::I8 => tracing::info!(
                                    f = field.idx,
                                    nm = field.name,
                                    v = i8::from_be_bytes(value[..].try_into()?)
                                ),
                                Kind::I16 => tracing::info!(
                                    f = field.idx,
                                    nm = field.name,
                                    v = i16::from_be_bytes(value[..].try_into()?)
                                ),
                                Kind::I32 => tracing::info!(
                                    f = field.idx,
                                    nm = field.name,
                                    v = i32::from_be_bytes(value[..].try_into()?)
                                ),
                                Kind::I64 => tracing::info!(
                                    f = field.idx,
                                    nm = field.name,
                                    v = i64::from_be_bytes(value[..].try_into()?)
                                ),
                                Kind::U8 => tracing::info!(
                                    f = field.idx,
                                    nm = field.name,
                                    v = u8::from_be_bytes(value[..].try_into()?)
                                ),
                                Kind::U16 => tracing::info!(
                                    f = field.idx,
                                    nm = field.name,
                                    v = u16::from_be_bytes(value[..].try_into()?)
                                ),
                                Kind::U32 => tracing::info!(
                                    f = field.idx,
                                    nm = field.name,
                                    v = u32::from_be_bytes(value[..].try_into()?)
                                ),
                                Kind::U64 => tracing::info!(
                                    f = field.idx,
                                    nm = field.name,
                                    v = u64::from_be_bytes(value[..].try_into()?)
                                ),
                                Kind::F32 => tracing::info!(
                                    f = field.idx,
                                    nm = field.name,
                                    v = f32::from_be_bytes(value[..].try_into()?)
                                ),
                                Kind::F64 => tracing::info!(
                                    f = field.idx,
                                    nm = field.name,
                                    v = f64::from_be_bytes(value[..].try_into()?)
                                ),
                                _ => {
                                    tracing::error!(
                                        "kind {:?} not yet supported as queryable",
                                        field.kind
                                    )
                                }
                            }
                            field_kind = field.kind.clone()
                        } else {
                            return Err(format!(
                                "no field idx {} for model {}",
                                field_idx, model_idx
                            )
                            .into());
                        }
                    } else {
                        field_kind = Kind::Uuid;
                    }

                    let field = schema.get_field(&field_idx.to_string())?;

                    let term = get_term(&field_kind, field, value)?;
                    let query = FuzzyTermQuery::new(term, 2, true);

                    let searcher = reader.searcher();
                    let docs = searcher.search(&query, &TopDocs::with_limit(255))?;

                    tracing::info!(docs = docs.len());

                    let mut results_builder =
                        flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
                    let mut results_vec = results_builder.start_vector();

                    let txn = match &txn {
                        Some(txn) => Transaction::Write(txn),
                        None => Transaction::Read(&ReadTransaction::new(self.env.clone())?),
                    };

                    match txn {
                        Transaction::Write(txn) => {
                            let access = txn.access();

                            for (_score, doc_addr) in docs {
                                let doc: TantivyDocument = searcher.doc(doc_addr)?;
                                if let Some(item_key) = doc.get_first(schema.get_field("0")?) {
                                    if let Some(item_key) = item_key.as_bytes() {
                                        let mut item_vec = results_vec.start_vector();

                                        count = self.build_item(
                                            model_config,
                                            &Accessor::Write(&access),
                                            item_key,
                                            &mut item_vec,
                                            ref_depth,
                                            count,
                                        )?;
                                        item_vec.end_vector();
                                    }
                                }
                            }
                        }
                        Transaction::Read(txn) => {
                            let access = txn.access();

                            for (_score, doc_addr) in docs {
                                let doc: TantivyDocument = searcher.doc(doc_addr)?;
                                if let Some(item_key) = doc.get_first(schema.get_field("0")?) {
                                    if let Some(item_key) = item_key.as_bytes() {
                                        let mut item_vec = results_vec.start_vector();

                                        count = self.build_item(
                                            model_config,
                                            &Accessor::Const(&access),
                                            item_key,
                                            &mut item_vec,
                                            ref_depth,
                                            count,
                                        )?;
                                        item_vec.end_vector();
                                    }
                                }
                            }
                        }
                    }

                    results_vec.end_vector();
                    tracing::info!(ct = count);

                    return Ok(Bytes::copy_from_slice(results_builder.view()));
                }
            }
            return Err(format!("no searchable index for idx {}", model_idx).into());
        }
        return Err(format!("no model config for idx {}", model_idx).into());
    }

    /// !! inefficient and only useful for admin purposes
    #[instrument(skip(self, model_idx, cursor), fields(i, nm), err)]
    pub fn list_model(
        &self,
        model_idx: u8,
        cursor: Option<&[u8]>,
    ) -> Result<Bytes, Box<dyn Error>> {
        if let Some(model_config) = self.model_configs.get(model_idx as usize) {
            let curr_span = tracing::Span::current();
            curr_span.record("i", &model_config.idx);
            curr_span.record("nm", &model_config.name);

            let mut index_key = BytesMut::new();

            index_key.put_u8(model_idx);
            index_key.put_u8(0);

            if let Some(cursor) = cursor {
                index_key.put(cursor);
            }

            let mut count = 0;

            let mut builder = flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
            let mut result = builder.start_vector();

            let txn = ReadTransaction::new(self.env.clone())?;
            let access = txn.access();

            let mut cursor = txn.cursor(self.index_db.clone())?;

            let (k, v) = cursor.seek_range_k(&access, &index_key[..])?;

            if k[0] == model_idx && k[1] == 0 {
                let mut first_item_vec = result.start_vector();
                count = self.build_item(
                    model_config,
                    &Accessor::Const(&access),
                    v,
                    &mut first_item_vec,
                    &RefDepth(vec![]),
                    count,
                )?;
                first_item_vec.end_vector();
            }

            loop {
                if let Ok((k, v)) = cursor.next::<[u8], [u8]>(&access) {
                    if k[1] != 0 {
                        break;
                    }

                    if k[0] == model_idx {
                        let mut item_vec = result.start_vector();
                        count = self.build_item(
                            model_config,
                            &Accessor::Const(&access),
                            v,
                            &mut item_vec,
                            &RefDepth(vec![]),
                            count,
                        )?;
                        item_vec.end_vector();
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }

            result.end_vector();
            tracing::info!(ct = count);

            Ok(Bytes::copy_from_slice(builder.view()))
        } else {
            Err(format!("no model with idx {}", model_idx).into())
        }
    }

    #[instrument(skip(self, model_idx, txn), fields(i, nm, uuid = Uuid::from_bytes(uuid).to_string()), err)]
    pub fn delete_model(
        &self,
        model_idx: u8,
        uuid: [u8; 16],
        txn: Option<WriteTransaction<'_>>,
    ) -> Result<(), Box<dyn Error>> {
        if let Some(model) = self.model_configs.get(model_idx as usize) {
            let curr_span = tracing::Span::current();
            curr_span.record("i", &model.idx);
            curr_span.record("nm", &model.name);

            let mut index_key = BytesMut::new();

            index_key.put_u8(model_idx);
            index_key.put_u8(0);
            index_key.put(&uuid[..]);

            let txn = match txn {
                Some(txn) => txn,
                None => WriteTransaction::new(self.env.clone())?,
            };

            {
                let mut access = txn.access();

                let item_key = access.get::<[u8], [u8]>(&self.index_db, &index_key)?;
                let item = access.get::<[u8], [u8]>(&self.item_db, &item_key)?;

                let item_key = Bytes::copy_from_slice(item_key);
                let item = Bytes::copy_from_slice(item);

                let root_vec = flexbuffers::Reader::get_root(&item[..])?.as_vector();

                for field in &model.fields {
                    let reader = root_vec.idx(field.idx as usize);

                    if let Kind::Ref {
                        model: _,
                        field: _,
                        many,
                    } = &field.kind
                    {
                        if let Some((
                            _ref_model_idx,
                            ref_field_idx,
                            ref_model_fields,
                            ref_is_many,
                        )) = self.cross_refs.get(&(model_idx, field.idx))
                        {
                            // many-to-many
                            if many == &Some(true) && *ref_is_many {
                                for ref_reader in reader.as_vector().iter() {
                                    let ref_item_id = ref_reader
                                        .as_vector()
                                        .iter()
                                        .map(|v| v.as_u8())
                                        .collect::<smallvec::SmallVec<[u8; 9]>>();

                                    // update foreign
                                    let ref_item = access
                                        .get::<[u8], [u8]>(&self.item_db, &ref_item_id[..])?;

                                    let root_vec =
                                        flexbuffers::Reader::get_root(ref_item)?.as_vector();
                                    let mut builder = flexbuffers::Builder::new(
                                        flexbuffers::BuilderOptions::SHARE_NONE,
                                    );
                                    let mut builder_vec = builder.start_vector();

                                    builder_vec.push(
                                        &*root_vec
                                            .idx(0)
                                            .as_vector()
                                            .iter()
                                            .map(|v| v.as_u8())
                                            .collect::<smallvec::SmallVec<[u8; 16]>>(),
                                    );

                                    for ref_field in ref_model_fields {
                                        if &ref_field.idx == ref_field_idx {
                                            let mut curr_refs = builder_vec.start_vector();

                                            for curr_ref in root_vec
                                                .idx(ref_field.idx as usize)
                                                .as_vector()
                                                .iter()
                                            {
                                                let mut curr_ref_bytes = BytesMut::new();

                                                for byte in curr_ref.as_vector().iter() {
                                                    curr_ref_bytes.put_u8(byte.as_u8());
                                                }

                                                if curr_ref_bytes != item_key {
                                                    curr_refs.push(&curr_ref_bytes[..]);
                                                }
                                            }

                                            curr_refs.end_vector();
                                        } else {
                                            ref_field.kind.copy_to(
                                                &root_vec.idx(ref_field.idx as usize),
                                                &mut builder_vec,
                                            )?;
                                        }
                                    }

                                    builder_vec.end_vector();
                                    let updated_ref_item = builder.view();

                                    access.put(
                                        &self.item_db,
                                        &ref_item_id[..],
                                        updated_ref_item,
                                        put::Flags::empty(),
                                    )?;
                                }

                            // one-of-many (on another record)
                            } else if *ref_is_many {
                                let ref_item_id = reader
                                    .as_vector()
                                    .iter()
                                    .map(|v| v.as_u8())
                                    .collect::<smallvec::SmallVec<[u8; 9]>>();

                                let ref_item =
                                    access.get::<[u8], [u8]>(&self.item_db, &ref_item_id[..])?;

                                let root_vec = flexbuffers::Reader::get_root(ref_item)?.as_vector();
                                let mut builder = flexbuffers::Builder::new(
                                    flexbuffers::BuilderOptions::SHARE_NONE,
                                );
                                let mut builder_vec = builder.start_vector();
                                builder_vec.push(
                                    &*root_vec
                                        .idx(0)
                                        .as_vector()
                                        .iter()
                                        .map(|v| v.as_u8())
                                        .collect::<smallvec::SmallVec<[u8; 16]>>(),
                                );

                                for ref_field in ref_model_fields {
                                    if &ref_field.idx == ref_field_idx {
                                        let mut curr_refs = builder_vec.start_vector();

                                        for curr_ref in
                                            root_vec.idx(ref_field.idx as usize).as_vector().iter()
                                        {
                                            let mut curr_ref_bytes = BytesMut::new();

                                            for byte in curr_ref.as_vector().iter() {
                                                curr_ref_bytes.put_u8(byte.as_u8());
                                            }

                                            if curr_ref_bytes != item_key {
                                                curr_refs.push(&curr_ref_bytes[..]);
                                            }
                                        }

                                        curr_refs.end_vector();
                                    } else {
                                        ref_field.kind.copy_to(
                                            &root_vec.idx(ref_field.idx as usize),
                                            &mut builder_vec,
                                        )?;
                                    }
                                }

                                builder_vec.end_vector();
                                let updated_ref_item = builder.view();

                                access.put(
                                    &self.item_db,
                                    &ref_item_id[..],
                                    updated_ref_item,
                                    put::Flags::empty(),
                                )?;

                            // many-to-one
                            } else {
                                if !reader.as_vector().is_empty() {
                                    return Err("item cannot be deleted as children still hold back reference".into());
                                }
                            }
                        }
                    } else {
                        if field.indexed == Some(true) {
                            let mut key = BytesMut::new();
                            key.put_u8(model_idx);
                            key.put_u8(field.idx);

                            match field.kind {
                                Kind::String => {
                                    key.put(reader.as_str().as_bytes());
                                }
                                Kind::Uuid => {
                                    for uuid_byte in reader.as_vector().iter() {
                                        key.put_u8(uuid_byte.as_u8());
                                    }
                                }
                                _ => {}
                            };

                            access.del_key(&self.index_db, &key[..])?;
                        }

                        if field.queryable == Some(true) {
                            let mut key = BytesMut::new();
                            key.put_u8(model_idx);
                            key.put_u8(field.idx);

                            match field.kind {
                                Kind::String => key.put(reader.as_str().as_bytes()),
                                Kind::Uuid => {
                                    for uuid_byte in reader.as_vector().iter() {
                                        key.put_u8(uuid_byte.as_u8());
                                    }
                                }
                                _ => {
                                    return Err(format!("cannot query on {:?}", field.kind).into());
                                }
                            }

                            let mut builder =
                                flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
                            let mut builder_vec = builder.start_vector();

                            if let Ok(list) = access.get::<[u8], [u8]>(&self.query_db, &key[..]) {
                                let root = flexbuffers::Reader::get_root(list)?;

                                for val in root.as_vector().iter() {
                                    let key = val
                                        .as_vector()
                                        .iter()
                                        .map(|v| v.as_u8())
                                        .collect::<smallvec::SmallVec<[u8; 9]>>();

                                    if &key[..] != &item_key[..] {
                                        builder_vec.push(&key[..]);
                                    }
                                }
                            }

                            builder_vec.end_vector();

                            let updated_list = builder.view();

                            access.put(
                                &self.query_db,
                                &key[..],
                                updated_list,
                                put::Flags::empty(),
                            )?;
                        }
                    }
                }

                if let Some(searchable) = self.model_search_indexes.get(model_idx as usize) {
                    if let Some((schema, index, _reader)) = searchable {
                        let id_field = schema.get_field("0")?;
                        let del_term = Term::from_field_bytes(id_field, &item_key[..]);

                        let mut index_writer: IndexWriter = index.writer(15_000_000)?;
                        index_writer.delete_term(del_term);

                        index_writer.commit()?;
                    }
                }

                access.del_key(&self.item_db, &item_key[..])?;
                access.del_key(&self.index_db, &index_key[..])?;
            }

            txn.commit()?;
        }

        Ok(())
    }
}
