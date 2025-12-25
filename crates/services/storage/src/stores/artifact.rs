use bytes::Bytes;
use saferlmdb::{
    self as lmdb, Database, DatabaseOptions, Environment, ReadTransaction, WriteTransaction, put,
};
use std::error::Error;
use std::sync::Arc;
use tracing::Level;
use tracing::instrument;

#[derive(Debug)]
pub enum ArtifactKind {
    Template,
    Action,
}

pub struct ArtifactStore {
    env: Arc<Environment>,

    /// stores artifacts to be executed by plugin and template tasks
    artifact_db: Arc<Database<'static>>,

    log_size: bool,
}

impl ArtifactStore {
    pub fn new(env: &Arc<Environment>, log_size: bool) -> Result<Self, Box<dyn Error>> {
        let artifact_db = Arc::new(Database::open(
            env.clone(),
            Some("artifact"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        Ok(Self {
            env: env.clone(),
            artifact_db,
            log_size,
        })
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
            access.put(&self.artifact_db, &key, content, &put::Flags::empty())?;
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
}
