use parking_lot::RwLock;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    error::Error,
    fs::File,
    io::{BufRead, BufReader},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};
use tantivy::{
    Index, IndexReader, IndexWriter, TantivyDocument,
    directory::MmapDirectory,
    schema::{FAST, STORED, STRING, Schema, TEXT},
};
use tokio_cron_scheduler::{Job, JobScheduler};

#[derive(Deserialize)]
struct LogSpan {
    // name: String,

    // env: Option<String>,
    domain: Option<String>,
    // id: Option<String>,

    // i: Option<u8>,
    // nm: Option<String>,

    // trigger: Option<String>,

    // flavor: Option<String>,
}

#[derive(Deserialize)]
struct LogFields {
    // message: Option<String>,

    // ip: Option<String>,
    // version: Option<String>,
    // method: Option<String>,
    // uri: Option<String>,
    // headers: Option<String>,
    // status: Option<u16>,

    // token: Option<String>,

    // ts: Option<String>,
    // path: Option<String>,
    // query: Option<String>,
    // correlation: Option<String>,
    // flags: Option<String>,
}

#[derive(Deserialize)]
struct LogLine {
    // timestamp: String,
    // level: String,
    // fields: LogFields,
    // span: LogSpan,
    spans: Vec<LogSpan>,
}

pub struct LogManager {
    dir: PathBuf,
    // todo: needs more than just static interval,
    // todo: but this gets *something* for now.
    interval_s: u64,

    domain_indexes: Arc<RwLock<BTreeMap<String, (Schema, Index, IndexReader)>>>,
}

impl LogManager {
    pub fn new(dir: PathBuf, interval_s: u64) -> Self {
        LogManager {
            dir,
            interval_s,
            domain_indexes: Arc::new(RwLock::new(BTreeMap::new())),
        }
    }

    pub fn add_domain(&self, domain: String) -> Result<(), Box<dyn Error>> {
        let mut schema_builder = Schema::builder();

        schema_builder.add_date_field("timestamp", FAST | STORED);
        schema_builder.add_text_field("level", STRING | STORED);
        schema_builder.add_json_field("fields", TEXT | STORED);
        schema_builder.add_json_field("spans", TEXT | STORED);

        let schema = schema_builder.build();

        let index_dir = self.dir.join("search").join(&domain);
        std::fs::create_dir_all(&index_dir)?;

        let dir = MmapDirectory::open(index_dir)?;
        let index = Index::open_or_create(dir, schema.clone())?;

        let reader = index
            .reader_builder()
            .reload_policy(tantivy::ReloadPolicy::OnCommitWithDelay);

        let mut di = self.domain_indexes.write();
        di.insert(domain, (schema, index, reader.try_into()?));

        Ok(())
    }

    fn index(
        dir: &PathBuf,
        domain_indexes: &Arc<RwLock<BTreeMap<String, (Schema, Index, IndexReader)>>>,
    ) -> Result<(), Box<dyn Error>> {
        let log_files = std::fs::read_dir(&dir)?;

        for log_file in log_files {
            let log_file = log_file?;

            let file = File::open(log_file.path())?;

            let reader = BufReader::new(file);

            for line in reader.lines() {
                let line = line?;

                let log = serde_json::from_str::<LogLine>(&line)?;

                let mut log_domain = String::new();

                for span in log.spans {
                    if span.domain.is_some() {
                        log_domain = span.domain.unwrap();
                        break;
                    }
                }

                let di = domain_indexes.read();

                if let Some((schema, index, _)) = di.get(&log_domain) {
                    let doc = TantivyDocument::parse_json(&schema, &line)?;

                    let mut index_writer: IndexWriter = index.writer(15_000_000)?;
                    index_writer.add_document(doc)?;

                    index_writer.commit()?;
                }
            }
        }

        Ok(())
    }

    pub async fn start(&self) -> Result<(), Box<dyn Error>> {
        let scheduler = JobScheduler::new().await?;

        let interval_s = self.interval_s;
        let dir = self.dir.clone();

        let domain_indexes = self.domain_indexes.clone();

        // ?? a version of this could use notify to watch for new logs or log files
        // - https://docs.rs/notify/latest/notify/
        scheduler
            .add(Job::new_repeated(
                Duration::from_secs(interval_s),
                move |_, _| {
                    match Self::index(&dir, &domain_indexes) {
                        Ok(()) => tracing::info!("logs indexed"),
                        Err(err) => tracing::error!(%err),
                    };
                },
            )?)
            .await?;

        scheduler.shutdown_on_ctrl_c();
        scheduler.start().await?;

        Ok(())
    }
}
