use std::num::{NonZeroU32, NonZeroUsize};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
/// Configuration for the deduplication filter
pub struct FilterConfig {
    /// The minimum number of records this filter will remember.
    ///
    /// Defaults to 4096.
    #[serde(default = "default_num_records")]
    pub num_records: NonZeroUsize,
    /// The minimum amount of time in milliseconds this filter will remember a record for.
    pub age: Option<NonZeroU32>,
    /// Number of frames. At most `num_frames + 1` frames will be allocated unless
    /// it conflicts with the `age` constraint.
    ///
    /// Defaults to 8.
    ///
    /// This can be configured to adjust the execution_time/memory_usage tradeoff
    /// So for a value of 8 we will have a 12.5% memory usage overhead and a 8x execution time overhead unless
    /// `age` constaint makes us allocate more inner filters than this, in that case we will have more overhead.
    #[serde(default = "default_num_frames")]
    pub num_frames: NonZeroUsize,
}

fn default_num_frames() -> NonZeroUsize {
    NonZeroUsize::new(8).unwrap()
}

fn default_num_records() -> NonZeroUsize {
    NonZeroUsize::new(4096).unwrap()
}

impl FilterConfig {
    /// Calculate indivudual frame capacity
    ///
    /// It returns a `frame_capacity` that satisfies `self.num_frames * frame_capacity >= self.num_records`
    pub fn frame_capacity(&self) -> usize {
        // We should have num_frames * frame_capacity(num_records) >= num_records
        //
        // round up when dividing
        (self.num_records.get() + self.num_frames.get() - 1) / self.num_frames.get()
    }
}
