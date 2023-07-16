use std::num::{NonZeroI64, NonZeroUsize};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
/// Configuration for the deduplication filter
pub struct FilterConfig {
    #[serde(flatten)]
    /// Kind of filter data structure to use.
    ///
    /// Bloom filter is ideal for saving space and execution time,
    /// but it isn't deterministic.
    ///
    /// HashMap is decent in both speed and space and it is also deterministic.
    ///
    /// BTreeMap might consume less memory than HashMap and might be faster,
    /// if the number of records per inner filter is low.
    ///
    /// If you don't know what to use, you probably want HashMap
    pub kind: FilterConfigKind,
    /// The minimum number of records this filter will remember.
    ///
    /// Defaults to 4096.
    #[serde(default = "default_num_records")]
    pub num_records: NonZeroUsize,
    /// The minimum amount of time in milliseconds this filter will remember a record for.
    pub age: Option<NonZeroI64>,
    /// Number of inner filters. At most `num_inner_filters` + 1 number of inner filters will be allocated unless
    /// it conflicts with the `age` constraint.
    ///
    /// Defaults to 8.
    ///
    /// This can be configured to adjust the execution_time/memory_usage tradeoff
    /// So for a value of 8 we will have a 12.5% memory usage overhead and a 8x execution time overhead unless
    /// `age` constaint makes us allocate more inner filters than this, in that case we will have more overhead.
    #[serde(default = "default_num_inner_filters")]
    pub num_inner_filters: NonZeroUsize,
}

fn default_num_inner_filters() -> NonZeroUsize {
    NonZeroUsize::new(8).unwrap()
}

fn default_num_records() -> NonZeroUsize {
    NonZeroUsize::new(4096).unwrap()
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(tag = "filterKind")]
#[serde(rename_all = "camelCase")]
/// Kind of filter data structure to use
pub enum FilterConfigKind {
    /// Bloom filter
    BloomFilter {
        /// Number of bits to use per unique key
        ///
        /// This is used to adjust the false positive rate of the bloom filter.
        ///
        /// More documentation about this can be found [here](https://github.com/apache/parquet-format/blob/master/BloomFilter.md#sizing-an-sbbf).
        ///
        /// Generally 10 is good if you want to have a false positive rate of 0.01
        bits_per_key: usize,
    },
    /// Hash set
    HashSet,
    /// B-Tree set
    BTreeSet,
}
