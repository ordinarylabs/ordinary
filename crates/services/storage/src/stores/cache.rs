use bytes::{BufMut, Bytes, BytesMut};
use saferlmdb::{
    self as lmdb, Database, DatabaseOptions, Environment, ReadTransaction, WriteTransaction, put,
};
use std::error::Error;
use std::sync::Arc;
use tracing::instrument;

#[derive(Debug)]
pub enum CacheKind {
    Template,
    Action,
    Integration,
}

#[derive(Debug)]
pub enum CacheCompression {
    Gzip,
    Zstd,
    Brotli,
    Deflate,
}

pub struct CacheStore {
    env: Arc<Environment>,

    /// stores cached results
    cache_db: Arc<Database<'static>>,

    log_size: bool,
}

impl CacheStore {
    pub fn new(env: &Arc<Environment>, log_size: bool) -> Result<Self, Box<dyn Error>> {
        let cache_db = Arc::new(Database::open(
            env.clone(),
            Some("cache"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        Ok(Self {
            env: env.clone(),
            cache_db,
            log_size,
        })
    }

    /// Check the `cache_db` for a hit; returns `Err()` if not.
    #[instrument(skip(self, cache_kind, _compression_kinds, idx, addr), err)]
    pub fn check_cache(
        &self,
        cache_kind: CacheKind,
        _compression_kinds: smallvec::SmallVec<[CacheCompression; 4]>,
        idx: u8,
        addr: &str,
    ) -> Result<Option<Bytes>, Box<dyn Error>> {
        let mut key = BytesMut::new();

        match cache_kind {
            CacheKind::Action => key.put_u8(0),
            CacheKind::Template => key.put_u8(1),
            CacheKind::Integration => key.put_u8(2),
        }

        key.put_u8(idx);
        key.put(addr.as_bytes());

        let txn = ReadTransaction::new(self.env.clone())?;
        let access = txn.access();

        if let Ok(result) = access.get(&self.cache_db, &key[..]) {
            Ok(Some(Bytes::copy_from_slice(result)))
        } else {
            Ok(None)
        }
    }

    /// Caches item for kind and index at specified addr.
    #[instrument(skip(self, cache_kind, _compression_kind, idx, addr, val), err)]
    pub fn write_cache(
        &self,
        cache_kind: CacheKind,
        _compression_kind: Option<CacheCompression>,
        idx: u8,
        addr: &str,
        val: &[u8],
    ) -> Result<(), Box<dyn Error>> {
        let mut key = BytesMut::new();

        match cache_kind {
            CacheKind::Action => key.put_u8(0),
            CacheKind::Template => key.put_u8(1),
            CacheKind::Integration => key.put_u8(2),
        }

        key.put_u8(idx);
        key.put(addr.as_bytes());

        if self.log_size {
            tracing::info!(
                size = %bytesize::ByteSize((val.len() + key.len()) as u64)
            );
        }

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();
            access.put(&self.cache_db, &key[..], val, &put::Flags::empty())?;
        }

        txn.commit()?;

        Ok(())
    }
}
