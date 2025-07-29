// ?? events get stored in a dedicated lmdb database
// ?? and a request ID is created upon entry, with details
// ?? about the event, and then that request ID is used
// ?? to read/write on the recorded event. we can worry
// ?? about event storage optimization later.

use bytes::{BufMut, Bytes, BytesMut};
use saferlmdb::{self as lmdb, Database, DatabaseOptions, Environment, WriteTransaction, put};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

#[derive(Deserialize, Serialize)]
pub struct MonitorConfig {}

pub struct Monitor {
    _config: MonitorConfig,

    env: Arc<Environment>,
    span_db: Arc<Database<'static>>,
}

impl Monitor {
    pub fn new(
        config: MonitorConfig,
        env: Arc<Environment>,
    ) -> Result<Monitor, Box<dyn std::error::Error>> {
        let span_db = Arc::new(Database::open(
            env.clone(),
            Some("span"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        Ok(Monitor {
            _config: config,

            env,
            span_db,
        })
    }

    pub fn open_span(&self) -> Result<[u8; 16], Box<dyn std::error::Error>> {
        let uuid = Uuid::now_v7();

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();
            access.put(&self.span_db, uuid.as_bytes(), &[0u8], put::Flags::empty())?;
        }

        txn.commit()?;

        Ok([0u8; 16])
    }

    // span uuid, template|extension|integration, idx, lvl, msg
    pub fn write_event(
        &self,
        uuid: &[u8; 16],
        loc: u8,
        idx: u8,
        lvl: u8,
        msg: &[u8],
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut builder = flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
        let mut builder_span = builder.start_vector();

        let mut event = BytesMut::with_capacity(msg.len() + 10);

        let start = SystemTime::now();
        let timestamp = start.duration_since(UNIX_EPOCH)?.as_millis();

        // loc (1 byte), idx (1 byte), lvl (1 byte), timestamp (8 bytes), msg (variable len)
        event.put_u8(loc);
        event.put_u8(idx);
        event.put_u8(lvl);
        event.put_u64(timestamp as u64);
        event.put(msg);

        builder_span.push(&event[..]);

        drop(event);

        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();
            let span = access.get::<[u8; 16], [u8]>(&self.span_db, uuid)?;

            if span.len() > 1 {
                let root = flexbuffers::Reader::get_root(&span[1..])?;
                let current_span = root.as_vector();

                current_span.iter().for_each(|event| {
                    let event_bytes: Bytes = event.as_vector().iter().map(|b| b.as_u8()).collect();

                    builder_span.push(&event_bytes[..]);

                    drop(event_bytes);
                });
            }

            builder_span.end_vector();

            access.put(&self.span_db, uuid, builder.view(), put::Flags::empty())?;
        }

        txn.commit()?;

        Ok(())
    }

    pub fn close_span(&self, uuid: &[u8; 16]) -> Result<(), Box<dyn std::error::Error>> {
        let txn = WriteTransaction::new(self.env.clone())?;

        {
            let mut access = txn.access();
            let span = access.get::<[u8; 16], [u8]>(&self.span_db, uuid)?;

            let mut replacement = BytesMut::with_capacity(span.len());
            replacement.put(span);
            // flip the open byte to closed
            replacement[0] = 1;

            access.put(&self.span_db, uuid, &replacement[..], put::Flags::empty())?;
        }

        txn.commit()?;

        Ok(())
    }

    // historical data
    pub fn read_closed_spans() {}

    // active and failed operations
    pub fn read_open_spans() {}
}
