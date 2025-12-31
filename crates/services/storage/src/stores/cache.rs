use bytes::{BufMut, Bytes, BytesMut};
use configinator::StoredCache as StoredCacheConfig;
use hashbrown::HashMap;
use parking_lot::Mutex;
use saferlmdb::{
    self as lmdb, Database, DatabaseOptions, Environment, ReadTransaction, WriteTransaction, put,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::error::Error;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tracing::instrument;

pub enum CacheKind {
    Template,
    Action,
    Integration,
}

impl CacheKind {
    fn as_u8(&self) -> u8 {
        match self {
            CacheKind::Action => 0,
            CacheKind::Template => 1,
            CacheKind::Integration => 2,
        }
    }
}

#[derive(Debug)]
pub enum CacheCompression {
    Gzip,
    Zstd,
    Brotli,
    Deflate,
}

impl CacheCompression {
    fn as_u8(&self) -> u8 {
        match self {
            CacheCompression::Gzip => 1,
            CacheCompression::Zstd => 2,
            CacheCompression::Brotli => 3,
            CacheCompression::Deflate => 4,
        }
    }

    #[must_use]
    pub fn as_char(&self) -> char {
        match self {
            CacheCompression::Gzip => '1',
            CacheCompression::Zstd => '2',
            CacheCompression::Brotli => '3',
            CacheCompression::Deflate => '4',
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            CacheCompression::Gzip => "gzip",
            CacheCompression::Zstd => "zstd",
            CacheCompression::Brotli => "br",
            CacheCompression::Deflate => "deflate",
        }
    }
}

#[derive(Debug)]
struct AddressDetails {
    /// what compression was used when stored
    compression: u8,

    /// unix timestamp of when the record was first stored
    stored_at: u64,

    /// unix timestamp of last time this record was hit
    last_hit: u64,

    /// total record size in bytes
    size: usize,

    /// distribution of hits within the sync window,
    /// chunked by the min clean interval.
    ///
    /// always increment `.last()` on hit, and always unshift
    /// `.first()` on clean.
    ///
    /// number of elements in the Vec are `frequency_window/avg(clean_interval.0, clean_interval.1)`
    hit_distribution: VecDeque<i64>,
}

/// `(cache_kind, idx) -> (total_size, total_count, { [addr] -> details[] }`
type AddressesMap = Arc<
    Mutex<
        HashMap<
            (u8, u8),
            (
                usize,
                usize,
                BTreeMap<String, smallvec::SmallVec<[AddressDetails; 5]>>,
            ),
        >,
    >,
>;

// todo: switch from `BTreeSet` to `BinaryHeap` with custom ordering.
// todo: current implementation basically only considers total hits in
// todo: the `frequency_window`.
type EvictionQueue = Arc<Mutex<BTreeSet<(i64, u64, usize, String, usize)>>>;

// !! precomputes the priority order for next "game-time" evictions
// !! during the cleanup. will recalculate weights on the fly if all
// !! pre-planned evictions have been used.

pub struct CacheStore {
    env: Arc<Environment>,

    /// stores cached results
    cache_db: Arc<Database<'static>>,

    log_size: bool,

    addresses_map: AddressesMap,
    eviction_queue: EvictionQueue,
}

impl CacheStore {
    pub fn new(env: &Arc<Environment>, log_size: bool) -> Result<Self, Box<dyn Error>> {
        let cache_db = Arc::new(Database::open(
            env.clone(),
            Some("cache"),
            &DatabaseOptions::new(lmdb::db::Flags::CREATE),
        )?);

        // todo: read all the addresses from `cache_db` on startup
        let addresses_map = Arc::new(Mutex::new(HashMap::new()));
        let eviction_queue = Arc::new(Mutex::new(BTreeSet::new()));

        Ok(Self {
            env: env.clone(),
            cache_db,
            log_size,
            addresses_map,
            eviction_queue,
        })
    }

    /// Check the `cache_db` for a hit; returns `Err()` if not.
    #[allow(clippy::type_complexity)]
    #[instrument(skip(self, cache_kind, compression, idx, addr), err)]
    pub fn check_cache<'a>(
        &self,
        cache_kind: &CacheKind,
        compression: &'a smallvec::SmallVec<[CacheCompression; 4]>,
        idx: u8,
        addr: &str,
    ) -> Result<Option<(Bytes, Option<&'a CacheCompression>)>, Box<dyn Error>> {
        let mut key = BytesMut::new();

        let addr_bytes = addr.as_bytes();
        let base_key_len = addr_bytes.len() + 2;

        key.put_u8(cache_kind.as_u8());
        key.put_u8(idx);
        key.put(addr_bytes);

        let txn = ReadTransaction::new(self.env.clone())?;
        let access = txn.access();

        for compression in compression {
            key.truncate(base_key_len);
            key.put_u8(compression.as_u8());

            if let Ok(result) = access.get(&self.cache_db, &key[..]) {
                let mut lock = self.addresses_map.lock();

                if let Some((_total_size, _total_count, addresses)) =
                    lock.get_mut(&(cache_kind.as_u8(), idx))
                    && let Some(details) = addresses.get_mut(addr)
                {
                    for details in details {
                        if details.compression == compression.as_u8() {
                            details.last_hit = SystemTime::now()
                                .duration_since(SystemTime::UNIX_EPOCH)?
                                .as_secs();

                            if let Some(back) = details.hit_distribution.back_mut() {
                                *back += 1;
                            }
                        }
                    }
                }

                return Ok(Some((Bytes::copy_from_slice(result), Some(compression))));
            }
        }

        key.truncate(base_key_len);
        key.put_u8(0);

        if let Ok(result) = access.get(&self.cache_db, &key[..]) {
            Ok(Some((Bytes::copy_from_slice(result), None)))
        } else {
            Ok(None)
        }
    }

    /// Caches item for kind and index at specified addr.
    #[instrument(skip(self, cache_kind, compression, idx, addr, val), err)]
    pub fn write_cache(
        &self,
        cache_kind: &CacheKind,
        compression: Option<&CacheCompression>,
        idx: u8,
        config: &StoredCacheConfig,
        addr: &str,
        val: &[u8],
    ) -> Result<(), Box<dyn Error>> {
        let mut base_key = BytesMut::new();

        base_key.put_u8(cache_kind.as_u8());
        base_key.put_u8(idx);

        let mut key = base_key.clone();
        key.put(addr.as_bytes());

        let compression = compression.map_or(0, CacheCompression::as_u8);
        key.put_u8(compression);

        let size = val.len() + key.len();

        if let Some(max_size) = config.max_size
            && size > max_size
        {
            tracing::warn!(
                address = addr,
                ?compression,
                "exceeds 'max_size' for entire cache"
            );
            return Ok(());
        }

        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)?
            .as_secs();

        let mut hit_distribution = VecDeque::new();
        hit_distribution.push_back(1);

        if self.log_size {
            tracing::info!(
                size = %bytesize::ByteSize(size as u64)
            );
        }

        let txn = WriteTransaction::new(self.env.clone())?;

        let mut lock = self.addresses_map.lock();

        if let Some((total_size, total_count, addresses)) = lock.get_mut(&(cache_kind.as_u8(), idx))
        {
            if let Some(max_size) = config.max_size
                && *total_size + size > max_size
            {
                let mut evicted_size: usize = 0;
                let mut lock = self.eviction_queue.lock();

                while evicted_size < size {
                    if let Some((_total_hits, _time_since_last_hit, size, address, index)) =
                        (*lock).pop_last()
                        && let Some(variations) = addresses.get_mut(&address)
                    {
                        let variation = variations.remove(index);

                        base_key.truncate(2);
                        base_key.put(address.as_bytes());
                        base_key.put_u8(variation.compression);

                        let mut access = txn.access();
                        access.del_key(&self.cache_db, &base_key[..])?;

                        evicted_size += size;
                    }
                }
            } else if let Some(max_count) = config.max_count
                && *total_count + 1 > max_count
            {
                let mut lock = self.eviction_queue.lock();

                if let Some((_total_hits, _time_since_last_hit, _size, address, index)) =
                    (*lock).pop_last()
                    && let Some(variations) = addresses.get_mut(&address)
                {
                    let variation = variations.remove(index);

                    base_key.put(address.as_bytes());
                    base_key.put_u8(variation.compression);

                    let mut access = txn.access();
                    access.del_key(&self.cache_db, &base_key[..])?;
                }
            }

            *total_size += size;
            *total_count += 1;

            let details = addresses
                .entry(addr.to_string())
                .or_insert(smallvec::SmallVec::new());

            let new_details = AddressDetails {
                compression,
                stored_at: now,
                last_hit: now,
                size,
                hit_distribution,
            };

            if let Some(existing_pos) = details.iter().position(|v| v.compression == compression) {
                details[existing_pos] = new_details;
            } else {
                details.push(new_details);
            }
        }

        drop(lock);

        {
            let mut access = txn.access();
            access.put(&self.cache_db, &key[..], val, &put::Flags::empty())?;
        }

        txn.commit()?;

        Ok(())
    }

    /// Cleans caches
    #[allow(clippy::missing_panics_doc, clippy::cast_precision_loss)]
    #[instrument(skip(self, cache_kind, config, idx), err)]
    pub fn clean_cache(
        &self,
        cache_kind: &CacheKind,
        config: &StoredCacheConfig,
        idx: u8,
    ) -> Result<(), Box<dyn Error>> {
        let mut key = BytesMut::new();

        key.put_u8(cache_kind.as_u8());
        key.put_u8(idx);

        let now = SystemTime::now();

        let now_unix = now.duration_since(SystemTime::UNIX_EPOCH)?.as_secs();

        let min_stored_at = now
            .checked_sub(Duration::from_secs(config.max_ttl.unwrap_or(600))) // todo: default should come from admin
            .expect("time to work")
            .duration_since(SystemTime::UNIX_EPOCH)?
            .as_secs();

        let min_last_hit = now
            .checked_sub(Duration::from_secs(config.hit_ttl.unwrap_or(300))) // todo: default should come from admin
            .expect("time to work")
            .duration_since(SystemTime::UNIX_EPOCH)?
            .as_secs();

        let max_distribution = config.frequency_window.map(|frequency_window| {
            // todo: pass this default and a range check from admin
            let (clean_min, clean_max) = config.clean_interval.unwrap_or((60, 60 * 3));

            let avg_clean_interval = (clean_min + clean_max) as f64 / 2.0;
            frequency_window as f64 / avg_clean_interval
        });

        let mut addrs_to_remove = vec![];
        let mut eviction_queue = BTreeSet::new();

        let mut lock = self.addresses_map.lock();

        if let Some((total_size, total_count, addresses)) = lock.get_mut(&(cache_kind.as_u8(), idx))
        {
            tracing::info!(count = total_count, size = total_size, "before");

            for (address, details) in addresses {
                for (i, variation) in details.iter_mut().enumerate() {
                    if variation.stored_at < min_stored_at || variation.last_hit < min_last_hit {
                        addrs_to_remove.push((address.clone(), variation.compression, i));
                    } else if let Some(max_distribution) = max_distribution {
                        if variation.hit_distribution.len() as f64 > max_distribution {
                            variation.hit_distribution.pop_front();
                        }

                        let total_hits: i64 = variation.hit_distribution.iter().sum();
                        let time_since_last_hit = now_unix - variation.last_hit;

                        // todo: calculate a weight based on `total_hits`, `time_since_last_hit` and `variation.size`.
                        // todo: consider including time-to-render in the weights as well.
                        eviction_queue.insert((
                            -total_hits,
                            time_since_last_hit,
                            variation.size,
                            address.clone(),
                            i,
                        ));
                    }
                }
            }
        }

        let txn = WriteTransaction::new(self.env.clone())?;

        if let Some((total_size, total_count, addresses)) = lock.get_mut(&(cache_kind.as_u8(), idx))
        {
            {
                let mut access = txn.access();

                for (remove_addr, compression, i) in &addrs_to_remove {
                    key.truncate(2);
                    key.put(remove_addr.as_bytes());
                    key.put_u8(*compression);

                    access.del_key(&self.cache_db, &key[..])?;

                    if let Some(variations) = addresses.get_mut(remove_addr) {
                        let variation = variations.remove(*i);

                        *total_size -= variation.size;
                        *total_count -= 1;
                    }
                }

                tracing::info!(count = total_count, size = total_size, "after");
            }
        }

        drop(lock);

        txn.commit()?;

        let mut lock = self.eviction_queue.lock();
        *lock = eviction_queue;

        Ok(())
    }

    /// Syncs in-memory variables to disk
    #[instrument(skip(self, cache_kind, idx), err)]
    pub fn sync_cache(&self, cache_kind: &CacheKind, idx: u8) -> Result<(), Box<dyn Error>> {
        let lock = self.addresses_map.lock();

        if let Some((_total_size, _total_count, _addresses)) = lock.get(&(cache_kind.as_u8(), idx))
        {
            // todo: sync the `stored_at`, `last_hit` and `hit_distribution`.
        }

        Ok(())
    }
}
