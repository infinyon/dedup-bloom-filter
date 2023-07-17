use std::collections::{BTreeSet as StdBTreeSet, VecDeque};
use std::{cmp, mem};

use boomphf::hashmap::BoomHashMap;

use crate::config::FilterConfig;

type PerfectHashSet = BoomHashMap<Vec<u8>, ()>;
type BTreeSet = StdBTreeSet<Vec<u8>>;

/// A frame represents a portion of the overall filter's memory
/// It has an inner filter and a youngest timestamp marker
struct Frame<F> {
    inner_filter: F,
    /// Timestamp of the youngest record inside this filter
    youngest: i64,
}

impl Frame<BTreeSet> {
    fn new() -> Frame<BTreeSet> {
        Frame {
            inner_filter: BTreeSet::new(),
            youngest: i64::MIN,
        }
    }

    /// Create a frame with perfect hash
    fn into_phf(self) -> Frame<PerfectHashSet> {
        let keys: Vec<_> = self.inner_filter.into_iter().collect();
        let values = vec![(); keys.len()];

        Frame {
            inner_filter: PerfectHashSet::new(keys, values),
            youngest: self.youngest,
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
    // This represents how many unique records are in the tip inner filter currently.
    tip_len: usize,
    cfg: FilterConfig,
    // Youngest timestamp encountered so far
    youngest: i64,
}

impl Filter {
    /// Create an empty filter using the configuration
    pub fn new(cfg: FilterConfig) -> Self {
        Self {
            frames: VecDeque::new(),
            tip: Frame::new(),
            tip_len: 0,
            cfg,
            youngest: i64::MIN,
        }
    }

    /// Insert key into the filter.
    ///
    /// If the filter did not previously contain this value, true is returned.
    pub fn insert(&mut self, key: Vec<u8>, timestamp: i64) -> bool {
        // Update latest timestamp
        self.youngest = cmp::max(timestamp, self.youngest);

        // Check if tip has expired and move it into the ring if it has
        if self.tip_len >= self.cfg.frame_capacity() {
            // Check if we have any extra frames and drop them
            if self.frames.len() >= self.cfg.num_frames.get() {
                // check if we have a minimum age constraint.
                // if we have a minimum age constaint, check if we can drop the extra frames.
                if let Some(minimum_age) = self.cfg.age {
                    let mut to_remove = Vec::new();
                    let num_extra_frames = self.frames.len() - self.cfg.num_frames.get();
                    for (i, frame) in self.frames.iter().take(num_extra_frames).enumerate() {
                        if (frame.youngest < self.youngest)
                            && ((self.youngest - frame.youngest) > minimum_age.get())
                        {
                            to_remove.push(i);
                        }
                    }

                    for i in to_remove {
                        self.frames.remove(i);
                    }
                } else {
                    // We try to drop a single inner filter, we can't have multiple droppable filters at once
                    // Since we don't have an age constraint
                    self.frames.pop_front();
                }
            }

            // Sift the tip into frames and create a new tip
            let frozen_frame = mem::replace(&mut self.tip, Frame::new()).into_phf();
            self.frames.push_back(frozen_frame);
            self.tip_len = 0;
        }

        let found = self
            .frames
            .iter()
            .any(|frame| frame.inner_filter.get(&key).is_some());

        let insert_res = self.tip.inner_filter.insert(key);
        self.tip.youngest = cmp::max(timestamp, self.tip.youngest);

        // Avoid increasing len if the tip already had this key.
        if insert_res {
            self.tip_len += 1;
        }

        insert_res && !found
    }
}
