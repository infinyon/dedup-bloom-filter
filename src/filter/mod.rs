use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, mem};

mod bloom_filter;
mod btreeset;
mod hashset;

/// Number of inner filters, this would mean we will have a maximum of
/// "num_records / 8 amount" (maybe 12.5%) of memory overhead, and
/// 8x query overhead which might be slightly imroved by compiler by re-using
/// the hash value and things like that.
///
/// This could also be made a config parameter.
const NUM_INNER_FILTERS: usize = 8;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct FilterConfig {
    kind: FilterConfigKind,
    num_records: usize,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
enum FilterConfigKind {
    BloomFilter { bits_per_key: usize },
    HashSet,
    BTreeSet,
}

trait FilterImpl: Send + Sync {
    /// Insert key into the filter.
    ///
    /// If the filter did not previously contain this value, true is returned.
    fn insert(&mut self, key: Vec<u8>) -> bool;

    /// Check if the filter contains a key
    fn contains(&self, key: &[u8]) -> bool;
}

pub struct Filter {
    ring: VecDeque<Box<dyn FilterImpl>>,
    // we use a separate field for tip instead of putting it into the ring to avoid doing
    // things like ring.front().unwrap().
    // This verifies (at compile time) that we at least have one inner filter at all times.
    tip: Box<dyn FilterImpl>,
    tip_len: usize,
    cfg: FilterConfig,
}

impl Filter {
    /// Create an empty filter using the configuration
    pub fn new(cfg: FilterConfig) -> Self {
        Self {
            ring: VecDeque::new(),
            tip: Self::construct_inner_filter(cfg.kind, cfg.num_records),
            tip_len: 0,
            cfg,
        }
    }

    /// Insert key into the filter.
    ///
    /// If the filter did not previously contain this value, true is returned.
    pub fn insert(&mut self, key: Vec<u8>) -> bool {
        // check if the tip is full
        if self.tip_len == Self::inner_filter_capacity(self.cfg.num_records) {
            // Check if we reached maximum inner filters.
            // We should have a maximum of NUM_INNER_FILTERS plus we have the tip.
            // So we will drop old filters only when we have num_records + INNER_FILTER_SIZE
            // number of records, which will ensure we don't drop any necessary data.
            if self.ring.len() == NUM_INNER_FILTERS {
                self.ring.pop_back();
            }

            self.ring.push_front(mem::replace(
                &mut self.tip,
                Self::construct_inner_filter(self.cfg.kind, self.cfg.num_records),
            ));

            self.tip_len = 0;
        }

        let found = self.ring.iter().any(|inner| inner.contains(&key));

        let insert_res = self.tip.insert(key);

        // Avoid increasing len if the tip already had this key.
        // Note that we can't do this optimization based on the inner filters in the ring
        // because we want to insert to the tip no matter what, because the inner filters in the ring
        // will expire before the current tip so the record will be lost from memory prematurely if
        // we skip inserting to the tip based on the inner filters in the ring.
        if insert_res {
            self.tip_len += 1;
        }

        insert_res && !found
    }

    fn construct_inner_filter(cfg: FilterConfigKind, num_records: usize) -> Box<dyn FilterImpl> {
        let cap = Self::inner_filter_capacity(num_records);
        match cfg {
            FilterConfigKind::BloomFilter { bits_per_key } => {
                Box::new(bloom_filter::BloomFilter::new(bits_per_key, cap))
            }
            FilterConfigKind::HashSet => Box::new(hashset::HashSet::with_capacity(cap)),
            FilterConfigKind::BTreeSet => Box::new(btreeset::BTreeSet::new()),
        }
    }

    fn inner_filter_capacity(num_records: usize) -> usize {
        // We should have NUM_INNER_FILTERS * inner_filter_capacity(num_records) >= num_records
        //
        // round up when dividing
        (num_records + NUM_INNER_FILTERS - 1) / NUM_INNER_FILTERS
    }
}
