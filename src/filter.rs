use std::collections::{BTreeSet as StdBTreeSet, VecDeque};
use std::num::NonZeroI64;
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
        let mut keys = self.inner_filter.into_iter().collect::<Vec<_>>();
        // This shouldn't exist, but we have to do this because of the api of boomphf
        let values = vec![(); keys.len()];

        keys.shrink_to_fit();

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

        if self.tip.inner_filter.len() >= self.cfg.frame_capacity() {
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

        !found_at_tip && !found
    }

    /// Checks if we have extra frames and removes them.
    fn remove_extra_frames(&mut self) {
        if self.frames.len() > self.cfg.num_frames.get() {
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

    fn remove_extra_frames_with_age(&mut self, minimum_age: NonZeroI64) {
        let mut to_remove = Vec::new();

        let num_extra_frames = self.frames.len() - self.cfg.num_frames.get();

        for (i, frame) in self.frames.iter().take(num_extra_frames).enumerate() {
            if (frame.latest_timestamp < self.latest_timestamp)
                && ((self.latest_timestamp - frame.latest_timestamp) > minimum_age.get())
            {
                to_remove.push(i);
            }
        }

        for i in to_remove {
            self.frames.remove(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_insert_simple() {
        let mut filter = Filter::new(FilterConfig {
            num_records: 5000.try_into().unwrap(),
            age: None,
            num_frames: 8.try_into().unwrap(),
        });

        assert!(filter.insert(&15u128.to_be_bytes(), 0));
        assert!(!filter.insert(&15u128.to_be_bytes(), 0));
        assert!(!filter.insert(&15u128.to_be_bytes(), 0));
        assert!(filter.insert(&12u128.to_be_bytes(), 0));
        assert!(!filter.insert(&12u128.to_be_bytes(), 0));
        assert!(!filter.insert(&15u128.to_be_bytes(), 0));
        assert!(!filter.insert(&12u128.to_be_bytes(), 0));

        assert_eq!(filter.tip.inner_filter.len(), 2);
        assert_eq!(filter.frames.len(), 0);
    }

    #[test]
    fn test_remove_extra_while_inserting() {
        let mut filter = Filter::new(FilterConfig {
            num_records: 16.try_into().unwrap(),
            age: None,
            num_frames: 4.try_into().unwrap(),
        });

        for i in 0..5i32 {
            assert!(filter.insert(&i.to_be_bytes(), 0));
        }
        assert_eq!(filter.frames.len(), 1);

        for i in 5..8i32 {
            assert!(filter.insert(&i.to_be_bytes(), 0));
        }
        assert_eq!(filter.frames.len(), 1);
        assert_eq!(filter.tip.inner_filter.len(), 4);

        assert!(filter.insert(&8i32.to_be_bytes(), 0));

        assert_eq!(filter.frames.len(), 2);
        assert_eq!(filter.tip.inner_filter.len(), 1);

        for i in 9..20i32 {
            assert!(filter.insert(&i.to_be_bytes(), 0));
        }

        assert_eq!(filter.frames.len(), 4);
        assert_eq!(filter.tip.inner_filter.len(), 4);

        assert!(filter.insert(&20i32.to_be_bytes(), 0));

        assert_eq!(filter.frames.len(), 4);
        assert_eq!(filter.tip.inner_filter.len(), 1);
    }

    #[test]
    fn test_remove_extra_by_count() {
        let keys = vec![
            b"1".to_vec(),
            b"2".to_vec(),
            b"3".to_vec(),
            b"4".to_vec(),
            b"5".to_vec(),
        ];

        let mut filter = Filter {
            frames: vec![
                Frame {
                    inner_filter: PerfectHashSet::new(keys.clone(), vec![(); keys.len()]),
                    latest_timestamp: i64::MAX,
                },
                Frame {
                    inner_filter: PerfectHashSet::new(keys.clone(), vec![(); keys.len()]),
                    latest_timestamp: i64::MIN,
                },
                Frame {
                    inner_filter: PerfectHashSet::new(keys.clone(), vec![(); keys.len()]),
                    latest_timestamp: i64::MIN,
                },
                Frame {
                    inner_filter: PerfectHashSet::new(keys.clone(), vec![(); keys.len()]),
                    latest_timestamp: i64::MIN,
                },
            ]
            .into(),
            tip: Frame {
                inner_filter: keys.into_iter().collect(),
                latest_timestamp: i64::MIN,
            },
            latest_timestamp: i64::MIN,
            cfg: FilterConfig {
                num_records: 15.try_into().unwrap(),
                age: None,
                num_frames: 3.try_into().unwrap(),
            },
        };

        filter.remove_extra_frames();

        assert_eq!(filter.frames.len(), 3);

        // make sure we dropped from the front of frames ring
        assert!(filter.frames.iter().all(|f| f.latest_timestamp != i64::MAX));
    }

    #[test]
    fn test_remove_extra_by_age() {
        let keys = vec![
            b"1".to_vec(),
            b"2".to_vec(),
            b"3".to_vec(),
            b"4".to_vec(),
            b"5".to_vec(),
        ];

        let mut filter = Filter {
            frames: vec![
                Frame {
                    inner_filter: PerfectHashSet::new(keys.clone(), vec![(); keys.len()]),
                    latest_timestamp: 130,
                },
                Frame {
                    inner_filter: PerfectHashSet::new(keys.clone(), vec![(); keys.len()]),
                    latest_timestamp: 140,
                },
                Frame {
                    inner_filter: PerfectHashSet::new(keys.clone(), vec![(); keys.len()]),
                    latest_timestamp: 150,
                },
                Frame {
                    inner_filter: PerfectHashSet::new(keys.clone(), vec![(); keys.len()]),
                    latest_timestamp: 160,
                },
                Frame {
                    inner_filter: PerfectHashSet::new(keys.clone(), vec![(); keys.len()]),
                    latest_timestamp: 170,
                },
                Frame {
                    inner_filter: PerfectHashSet::new(keys.clone(), vec![(); keys.len()]),
                    latest_timestamp: 180,
                },
            ]
            .into(),
            tip: Frame {
                inner_filter: keys.into_iter().collect(),
                latest_timestamp: 185,
            },
            latest_timestamp: 201,
            cfg: FilterConfig {
                num_records: 15.try_into().unwrap(),
                age: Some(70.try_into().unwrap()),
                num_frames: 3.try_into().unwrap(),
            },
        };

        filter.remove_extra_frames();

        // only should remove the oldest frame because 201 - 70 = 131 and the latest timestamp of that frame is 130.
        // It shouldn't remove other frames even though they are over the `num_records` limit
        assert_eq!(filter.frames.len(), 5);

        // verify that it removed the frame with `latest_timestamp = 130`
        assert!(filter.frames.iter().all(|f| f.latest_timestamp > 130));
    }

    #[test]
    // test if the filter inserts a value at the tip and detects that it already existed in the frames ring
    fn test_duplicate_in_frames() {
        let keys = vec![
            b"1".to_vec(),
            b"2".to_vec(),
            b"3".to_vec(),
            b"4".to_vec(),
            b"5".to_vec(),
        ];

        let mut filter = Filter {
            frames: vec![Frame {
                inner_filter: PerfectHashSet::new(keys.clone(), vec![(); keys.len()]),
                latest_timestamp: i64::MIN,
            }]
            .into(),
            tip: Frame {
                // 1 won't be in the tip
                inner_filter: keys.into_iter().skip(1).collect(),
                latest_timestamp: i64::MIN,
            },
            latest_timestamp: i64::MIN,
            cfg: FilterConfig {
                num_records: 15.try_into().unwrap(),
                age: None,
                num_frames: 3.try_into().unwrap(),
            },
        };

        assert!(!filter.tip.inner_filter.contains(b"1".as_ref()));

        // should be found in the frame inside the frames ring,
        // even though it isn't in the tip
        assert!(!filter.insert(b"1", 1131));

        // it should be inserted to the tip now
        assert!(filter.tip.inner_filter.contains(b"1".as_ref()));

        // check that the timestamp is updated
        assert_eq!(filter.latest_timestamp, 1131);
    }
}
