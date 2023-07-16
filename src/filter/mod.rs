use std::{cmp, collections::VecDeque, mem};

mod bloom_filter;
mod btreeset;
mod config;
mod hashset;
mod zero_filter;

pub use config::{FilterConfig, FilterConfigKind};

trait InnerFilter: Send + Sync {
    /// Insert key into the filter.
    ///
    /// If the filter did not previously contain this value, true is returned.
    fn insert(&mut self, key: Vec<u8>) -> bool;

    /// Check if the filter contains a key
    fn contains(&self, key: &[u8]) -> bool;
}

/// A frame represents a portion of the overall filter's memory
/// It has an inner filter and a youngest timestamp marker
struct Frame {
    inner_filter: Box<dyn InnerFilter>,
    /// Timestamp of the youngest record inside this filter
    youngest: i64,
}

pub struct Filter {
    // Queue of inner filters, oldest inner filter is dropped when capacity is full.
    // The memory of the dropped filter is also dropped right now which might be a waste,
    // we can ideally reset the filter and re-use this memory in the future.
    // This might help with execution time bounds of this smartmodule since possible allocation
    // might make processing of a single record take much longer than the average case.
    ring: VecDeque<Frame>,
    // we use a separate field for tip instead of putting it into the ring to avoid doing
    // things like ring.front().unwrap().
    // This verifies (at compile time) that we at least have one inner filter at all times.
    tip: Frame,
    // This represents how many unique records are in the tip inner filter currently.
    tip_len: usize,
    cfg: FilterConfig,
}

impl Filter {
    /// Create an empty filter using the configuration
    pub fn new(cfg: FilterConfig) -> Self {
        let tip = Self::construct_empty_frame(&cfg);

        Self {
            ring: VecDeque::new(),
            tip,
            tip_len: 0,
            cfg,
        }
    }

    /// Insert key into the filter.
    ///
    /// If the filter did not previously contain this value, true is returned.
    pub fn insert(&mut self, key: Vec<u8>, timestamp: i64) -> bool {
        // Check if tip has expired and move it into the ring if it has
        if self.tip_is_full() {
            // Check if we reached maximum inner filters.
            // We should have a maximum of NUM_INNER_FILTERS plus we have the tip.
            // So we will drop old filters only when we have num_records + INNER_FILTER_SIZE
            // number of records, which will ensure we don't drop any necessary data.
            if self.ring.len() >= self.cfg.num_inner_filters.get() {
                // Note about self.ring.pop_back():
                // This drops memory as well, ideally we would want to re-use this memory
                // in order to avoid calling the allocator, because calling the allocator
                // might result in spikes in the processing time of records

                // check if we have a minimum age constraint.
                // if we have a minimum age constaint, check if we can drop the extra frames.
                // We don't know for sure if this is the oldest frame since the records my be coming out of order??.
                if let Some(minimum_age) = self.cfg.age {
                    let num_extra_filters = self.ring.len() - self.cfg.num_inner_filters.get();
                    for frame in self.ring.iter_mut().take(num_extra_filters) {
                        if (frame.youngest < timestamp)
                            && ((timestamp - frame.youngest) > minimum_age.get())
                        {
                            // "drop" this filter in order to save memory.
                            // We don't need it anymore since it is out of the num_records range
                            // and older than the required age
                            let _ = mem::replace(frame, Self::construct_zero_frame());
                        }
                    }
                } else {
                    self.ring.pop_back();
                }
            }

            let new_tip = Self::construct_empty_frame(&self.cfg);

            self.ring.push_front(mem::replace(&mut self.tip, new_tip));
            self.tip_len = 0;
        }

        let found = self
            .ring
            .iter()
            .any(|frame| frame.inner_filter.contains(&key));

        let insert_res = self.tip.inner_filter.insert(key);
        self.tip.youngest = cmp::max(timestamp, self.tip.youngest);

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

    /// Returns true if the tip is at full capacity
    fn tip_is_full(&self) -> bool {
        self.tip_len
            >= Self::inner_filter_capacity(
                self.cfg.num_inner_filters.get(),
                self.cfg.num_records.get(),
            )
    }

    /// consturct an empty frame using the given config
    fn construct_empty_frame(cfg: &FilterConfig) -> Frame {
        Frame {
            inner_filter: Self::construct_inner_filter(cfg),
            youngest: i64::MIN,
        }
    }

    /// construct a zero_allocation/useless frame
    fn construct_zero_frame() -> Frame {
        Frame {
            inner_filter: Box::new(zero_filter::ZeroFilter),
            youngest: i64::MIN,
        }
    }

    /// Constructs an inner filter with given config
    fn construct_inner_filter(cfg: &FilterConfig) -> Box<dyn InnerFilter> {
        let cap = Self::inner_filter_capacity(cfg.num_inner_filters.get(), cfg.num_records.get());
        match cfg.kind {
            FilterConfigKind::BloomFilter { bits_per_key } => {
                Box::new(bloom_filter::BloomFilter::new(bits_per_key, cap))
            }
            FilterConfigKind::HashSet => Box::new(hashset::HashSet::with_capacity(cap)),
            FilterConfigKind::BTreeSet => Box::new(btreeset::BTreeSet::new()),
        }
    }

    /// Calculate inner filter capacity based on given parameters
    ///
    /// Doesn't take &self because it has to be called inside `Self::new`
    fn inner_filter_capacity(num_inner_filters: usize, num_records: usize) -> usize {
        // We should have num_inner_filters * inner_filter_capacity(num_records) >= num_records
        //
        // round up when dividing
        (num_records + num_inner_filters - 1) / num_inner_filters
    }
}
