use bytes::{BufMut, Bytes, BytesMut};
use ordinary_config::CompressionAlgorithm;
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

    #[instrument(skip(self, asset, path, compression), err)]
    pub fn put_asset(
        &self,
        path: &str,
        asset: &[u8],
        compression: Option<&CompressionAlgorithm>,
    ) -> Result<(), Box<dyn Error>> {
        let mut key = BytesMut::with_capacity(path.len() + 1);
        key.put(path.as_bytes());

        if let Some(compression) = compression {
            key.put_u8(compression.as_u8());
        }

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();
            access.put(&self.asset_db, key.as_ref(), asset, &put::Flags::empty())?;
        }

        txn.commit()?;

        if self.log_size {
            tracing::info!(
                path,
                compression = match compression {
                    Some(c) => c.as_str(),
                    None => "none"
                },
                size = %bytesize::ByteSize((key.len() + asset.len()) as u64).display().si_short()
            );
        } else {
            tracing::info!(
                path,
                compression = match compression {
                    Some(c) => c.as_str(),
                    None => "none",
                }
            );
        }

        Ok(())
    }

    #[instrument(skip(self, path, compression), err(level = Level::WARN))]
    pub fn get(
        &self,
        path: &str,
        compression: Option<&CompressionAlgorithm>,
    ) -> Result<Bytes, Box<dyn Error>> {
        tracing::info!(
            path,
            compression = match compression {
                Some(c) => c.as_str(),
                None => "none",
            }
        );

        let mut key = BytesMut::with_capacity(path.len() + 1);
        key.put(path.as_bytes());

        if let Some(compression) = compression {
            key.put_u8(compression.as_u8());
        }

        let txn = ReadTransaction::new(self.env.clone())?;

        let access = txn.access();
        let result = access.get(&self.asset_db, key.as_ref())?;

        Ok(Bytes::copy_from_slice(result))
    }

    #[instrument(skip(self, path), err)]
    pub fn del_asset(
        &self,
        path: &str,
        compression: Option<&CompressionAlgorithm>,
    ) -> Result<(), Box<dyn Error>> {
        tracing::info!(
            path,
            compression = match compression {
                Some(c) => c.as_str(),
                None => "none",
            }
        );

        let mut key = BytesMut::with_capacity(path.len() + 1);
        key.put(path.as_bytes());

        if let Some(compression) = compression {
            key.put_u8(compression.as_u8());
        }

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();
            access.del_key(&self.asset_db, key.as_ref())?;
        }

        txn.commit()?;

        Ok(())
    }
}
