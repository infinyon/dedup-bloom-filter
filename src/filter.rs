use std::collections::{BTreeSet as StdBTreeSet, VecDeque};
use std::num::NonZeroU128;
use std::{cmp, mem};

use boomphf::hashmap::BoomHashMap;
use fluvio_smartmodule::Record;

use crate::config::FilterConfig;

type PerfectHashSet = BoomHashMap<Vec<u8>, ()>;
type BTreeSet = StdBTreeSet<Vec<u8>>;

/// A frame represents a portion of the overall filter's memory
/// It has an inner filter and a youngest timestamp marker
struct Frame<F> {
    inner_filter: F,
    /// Timestamp of the latest record inside this filter
    latest_timestamp: i64,
}

impl Frame<BTreeSet> {
    fn new() -> Frame<BTreeSet> {
        Frame {
            inner_filter: BTreeSet::new(),
            latest_timestamp: i64::MIN,
        }
    }

    /// Create a frame with perfect hash
    fn into_phf(self) -> Frame<PerfectHashSet> {
        let keys: Vec<_> = self.inner_filter.into_iter().collect();
        let values = vec![(); keys.len()];

        Frame {
            inner_filter: PerfectHashSet::new(keys, values),
            latest_timestamp: self.latest_timestamp,
        }
    }
}

/// A filter that can be used for deterministic deduplication.
pub struct Filter {
    // Queue of frames, oldest frame is dropped when capacity is full.
    frames: VecDeque<Frame<PerfectHashSet>>,
    // we use a separate field for tip instead of putting it into the ring to avoid doing
    // things like ring.front().unwrap().
    // This verifies (at compile time) that we at least have one inner filter at all times.
    tip: Frame<BTreeSet>,
    // latest timestamp encountered so far
    latest_timestamp: i64,
    cfg: FilterConfig,
}

impl Filter {
    /// Create an empty filter using the configuration
    pub fn new(cfg: FilterConfig) -> Self {
        Self {
            frames: VecDeque::new(),
            tip: Frame::new(),
            latest_timestamp: i64::MIN,
            cfg,
        }
    }

    /// Insert a record into the filter
    ///
    /// If the filter did not previously contain this record, true is returned.
    pub fn insert_record(&mut self, record: &Record) -> bool {
        /// Get the absolute timestamp of a record.
        ///
        /// This isn't implemented properly due to current limitations.
        ///
        /// TODO: fix this when the real absolute timestamp is available.
        fn get_absolute_timestamp_of_record(record: &Record) -> i64 {
            record.get_header().get_offset_delta()
        }

        let timestamp = get_absolute_timestamp_of_record(record);
        let key = match &record.key {
            Some(key) => key,
            // We assume the record is unique if it doesn't have a key
            None => return true,
        };

        self.insert(key.as_ref(), timestamp)
    }

    /// Insert key into the filter.
    ///
    /// If the filter did not previously contain this value, true is returned.
    fn insert(&mut self, key: &[u8], timestamp: i64) -> bool {
        // Update latest timestamp
        self.latest_timestamp = cmp::max(timestamp, self.latest_timestamp);

        if u64::try_from(self.tip.inner_filter.len()).unwrap() >= self.cfg.frame_capacity() {
            // Sift the tip into frames and create a new tip
            let frozen_frame = mem::replace(&mut self.tip, Frame::new()).into_phf();
            self.frames.push_back(frozen_frame);
        }

        self.remove_extra_frames();

        let found = self
            .frames
            .iter()
            .any(|frame| frame.inner_filter.get(key).is_some());

        let found_at_tip = self.tip.inner_filter.contains(key);
        self.tip.latest_timestamp = cmp::max(timestamp, self.tip.latest_timestamp);
        if !found_at_tip {
            self.tip.inner_filter.insert(key.to_owned());
        }

        found_at_tip && !found
    }

    /// Checks if we have extra frames and removes them.
    fn remove_extra_frames(&mut self) {
        if u64::try_from(self.frames.len()).unwrap() > self.cfg.num_frames.get() {
            // check if we have a minimum age constraint.
            // if we have a minimum age constaint, check if we can drop the extra frames.
            if let Some(minimum_age) = self.cfg.age {
                self.remove_extra_frames_with_age(minimum_age);
            } else {
                // We drop a single inner filter, we can't have multiple droppable filters at once
                // Since we don't have an age constraint
                self.frames.pop_front();
            }
        }
    }

    fn remove_extra_frames_with_age(&mut self, minimum_age: NonZeroU128) {
        let mut to_remove = Vec::new();

        let num_extra_frames =
            self.frames.len() - usize::try_from(self.cfg.num_frames.get()).unwrap();

        for (i, frame) in self.frames.iter().take(num_extra_frames).enumerate() {
            if (frame.latest_timestamp < self.latest_timestamp)
                && (u128::try_from(self.latest_timestamp - frame.latest_timestamp).unwrap()
                    > minimum_age.get())
            {
                to_remove.push(i);
            }
        }

        for i in to_remove {
            self.frames.remove(i);
        }
    }
}
