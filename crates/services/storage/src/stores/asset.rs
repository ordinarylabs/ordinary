use bytes::Bytes;
use saferlmdb::{
    self as lmdb, Database, DatabaseOptions, Environment, ReadTransaction, WriteTransaction, put,
};
use std::error::Error;
use std::sync::Arc;
use tracing::{Level, instrument};

pub struct AssetStore {
    env: Arc<Environment>,

    /// stores static assets to be served by web server
    asset_db: Arc<Database<'static>>,

    log_size: bool,
}

impl AssetStore {
    pub fn new(env: &Arc<Environment>, log_size: bool) -> Result<Self, Box<dyn Error>> {
        let asset_db = Arc::new(Database::open(
            env.clone(),
            Some("asset"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        Ok(Self {
            env: env.clone(),
            asset_db,
            log_size,
        })
    }

    #[instrument(skip(self, asset, path), err)]
    pub fn put_asset(&self, path: &str, asset: &[u8]) -> Result<(), Box<dyn Error>> {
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
            access.put(&self.asset_db, path_bytes, asset, &put::Flags::empty())?;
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
}
