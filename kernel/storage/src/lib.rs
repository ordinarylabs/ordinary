use std::collections::BTreeMap;
use std::sync::Arc;

use parking_lot::Mutex;

use saferlmdb::{self as lmdb, Database, DatabaseOptions, EnvBuilder, Environment, Stat};

pub use bytes;
pub use cbwaw;

use bytes::Bytes;
use cbwaw::{DefaultCipherSuite, ServerSetup};

pub mod ops;

const MAX_USERNAME_LEN: u8 = 255;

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
pub struct Core {
    opaque: ServerSetup<DefaultCipherSuite>,
    token_key: &'static [u8],

    /// DB env
    env: Arc<Environment>,

    /// (object_uuid | user_uuid).group_id.action -> []
    /// is DUPSORT, and DUPFIXED
    group_db: Arc<Database<'static>>,

    /// single record:
    /// key([ grandparent ][ kind ][ parent ]) -> value([ content ])
    ///
    /// parent relationship:
    /// key([ grandparent ][ kind ][ parent ]) -> value([ content ])
    ///                        key([ parent ][ kind ][ child ]) -> value([ content ])
    object_db: Arc<Database<'static>>,

    /// username -> user_uuid.password_file
    auth_db: Arc<Database<'static>>,

    /// user_uuid -> state
    auth_state: Arc<Mutex<BTreeMap<[u8; 16], Vec<u8>>>>,
}

impl Core {
    pub fn new(
        opaque: ServerSetup<DefaultCipherSuite>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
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

        let group_db = Arc::new(Database::open(
            env.clone(),
            Some("0"),
            &DatabaseOptions::new(
                lmdb::db::Flags::DUPSORT | lmdb::db::Flags::DUPFIXED | lmdb::db::Flags::CREATE,
            ),
        )?);

        let object_db = Arc::new(Database::open(
            env.clone(),
            Some("1"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        let auth_db = Arc::new(Database::open(
            env.clone(),
            Some("2"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        let auth_state = Arc::new(Mutex::new(BTreeMap::new()));

        Ok(Self {
            opaque,
            token_key: b"TODO: replace",
            env,
            group_db,
            object_db,
            auth_db,
            auth_state,
        })
    }

    pub fn stat(&self) -> Result<Stat, Box<dyn std::error::Error>> {
        let stat = self.env.stat()?;
        return Ok(stat);
    }

    // registration
    pub fn registration_start(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        ops::registration_start::handle(self, payload)
    }
    pub fn registration_finish(&self, payload: Bytes) -> Result<(), Box<dyn std::error::Error>> {
        ops::registration_finish::handle(self, payload)
    }

    // login
    pub fn login_start(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        ops::login_start::handle(self, payload)
    }
    pub fn login_finish(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        ops::login_finish::handle(self, payload)
    }

    // access
    pub fn access_get(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        ops::access_get::handle(self, payload)
    }

    // permission groups
    pub fn group_create(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        ops::group_create::handle(self, payload)
    }
    pub fn group_assign(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        ops::group_assign::handle(self, payload)
    }

    // storage
    pub fn storage_put(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        ops::storage_put::handle(self, payload)
    }
    pub fn storage_query(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        ops::storage_query::handle(self, payload)
    }
    pub fn storage_delete(&self, payload: Bytes) -> Result<Bytes, Box<dyn std::error::Error>> {
        ops::storage_delete::handle(self, payload)
    }
}
