use sbbf_rs_safe::Filter as Sbbf;
use xxhash_rust::xxh3::xxh3_64;

use super::InnerFilter;

pub struct BloomFilter(Sbbf);

impl BloomFilter {
    pub fn new(bits_per_key: usize, num_keys: usize) -> Self {
        Self(Sbbf::new(bits_per_key, num_keys))
    }
}

impl InnerFilter for BloomFilter {
    fn insert(&mut self, key: Vec<u8>) -> bool {
        !self.0.insert_hash(xxh3_64(&key))
    }

    fn contains(&self, key: &[u8]) -> bool {
        self.0.contains_hash(xxh3_64(key))
    }

    fn reset(&mut self) {
        self.0.reset()
    }
}
